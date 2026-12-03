-- Team share (docs/team-share-plan.md): an admin shares token accounts with team members, end to
-- end encrypted to each member's sync key. The server holds ciphertext, the public half of each
-- user's sync key, and team metadata. It never holds a token.
--
-- The API checks membership and role in the statement that touches a row (internal/teams). Caps
-- live here, as triggers that lock the team's (or user's) row first, as in 0003_sync.sql, so two
-- requests at once cannot both take the last slot. Everything cascades from users and teams.

-- The recipient (public key, age1…) of the user's sync key. Shares and team keys are encrypted to
-- it; replacing it with another one drops them (internal/teams).
create table user_recipients (
    user_id uuid primary key references users (user_id) on delete cascade,
    recipient text not null constraint user_recipients_recipient_check
        check (recipient ~ '^age1[qpzry9x8gf2tvdw0s3jn54khce6mua7l]{58}$'),
    fingerprint text not null constraint user_recipients_fingerprint_check
        check (fingerprint ~ '^[0-9a-f]{4} [0-9a-f]{4} [0-9a-f]{4} [0-9a-f]{4}$'),
    updated_at timestamptz not null default now()
);

create trigger user_recipients_consent before insert on user_recipients
    for each row execute function require_consent('sync');

-- epoch is the current team key's: 0 until an admin publishes the first one.
create table teams (
    team_id uuid primary key default gen_random_uuid(),
    name text not null constraint teams_name_check
        check (char_length(name) between 1 and 64 and name !~ '[[:cntrl:]]'),
    created_by uuid references users (user_id) on delete set null,
    created_at timestamptz not null default now(),
    epoch bigint not null default 0 constraint teams_epoch_check check (epoch >= 0)
);

create table team_members (
    team_id uuid not null references teams (team_id) on delete cascade,
    user_id uuid not null references users (user_id) on delete cascade,
    role text not null constraint team_members_role_check check (role in ('admin', 'member')),
    label text not null constraint team_members_label_check
        check (char_length(label) between 1 and 64 and label !~ '[[:cntrl:]]'),
    status text not null constraint team_members_status_check check (status in ('pending', 'active')),
    joined_at timestamptz not null default now(),
    primary key (team_id, user_id)
);
create index team_members_user on team_members (user_id);

-- 20 members per team, pending ones included, and 5 teams per user.
create function team_members_limit() returns trigger language plpgsql as $$
begin
    perform 1 from teams where team_id = new.team_id for no key update;
    if (select count(*) from team_members where team_id = new.team_id) >= 20 then
        raise exception 'a team holds at most 20 members'
            using errcode = 'check_violation', constraint = 'team_members_limit';
    end if;
    perform 1 from users where user_id = new.user_id for no key update;
    if (select count(*) from team_members where user_id = new.user_id) >= 5 then
        raise exception 'a user is in at most 5 teams'
            using errcode = 'check_violation', constraint = 'team_members_limit';
    end if;
    return new;
end
$$;

create trigger team_members_limit before insert on team_members
    for each row execute function team_members_limit();

-- The API never lets the last admin go (last_admin). A user deleted by expiry still can: then the
-- longest-standing active member becomes admin, and a team left with no active member goes.
create function team_members_keep_admin() returns trigger language plpgsql as $$
begin
    if old.role <> 'admin' or old.status <> 'active'
       or not exists (select 1 from teams where team_id = old.team_id) then -- the team is going
        return null;
    end if;
    if exists (select 1 from team_members
               where team_id = old.team_id and role = 'admin' and status = 'active') then
        return null;
    end if;
    update team_members set role = 'admin'
        where (team_id, user_id) = (select team_id, user_id from team_members
                                    where team_id = old.team_id and status = 'active'
                                    order by joined_at, user_id limit 1);
    if not found then
        delete from teams where team_id = old.team_id;
    end if;
    return null;
end
$$;

create trigger team_members_keep_admin after delete on team_members
    for each row execute function team_members_keep_admin();

-- A code invite stores only code_hash (SHA-256 hex of the code). An email invite has no code: it
-- is joined by invite_id, and only by a caller whose verified token email is `email`. The email is
-- cleared when the invite is accepted, revoked, or can no longer be accepted (the hourly sweep).
-- Revoking expires the invite rather than deleting it, so it still counts toward the daily cap.
create table team_invites (
    invite_id uuid primary key default gen_random_uuid(),
    team_id uuid not null references teams (team_id) on delete cascade,
    code_hash text unique constraint team_invites_code_hash_check check (code_hash ~ '^[0-9a-f]{64}$'),
    by_email boolean not null,
    email text constraint team_invites_email_check
        check (char_length(email) between 3 and 254 and email ~ '^[^[:space:][:cntrl:]<>@]+@[^[:space:][:cntrl:]<>@]+$'),
    invited_by text not null, -- the inviting admin's label in the team, shown to the invitee
    expires_at timestamptz not null,
    max_uses int not null constraint team_invites_max_uses_check check (max_uses between 1 and 50),
    uses int not null default 0 constraint team_invites_uses_check check (uses between 0 and max_uses),
    created_by uuid references users (user_id) on delete set null,
    created_at timestamptz not null default now(),
    constraint team_invites_kind_check check (
        (by_email and code_hash is null and max_uses = 1) or (not by_email and code_hash is not null and email is null))
);
create index team_invites_team on team_invites (team_id, created_at);
create index team_invites_email on team_invites (lower(email)) where email is not null;

-- 20 invites per team a day, revoked ones included: invites can send mail, and the cap bounds it.
create function team_invites_limit() returns trigger language plpgsql as $$
begin
    perform 1 from teams where team_id = new.team_id for no key update;
    if (select count(*) from team_invites
        where team_id = new.team_id and created_at > now() - interval '1 day') >= 20 then
        raise exception 'a team creates at most 20 invites a day'
            using errcode = 'check_violation', constraint = 'team_invites_limit';
    end if;
    return new;
end
$$;

create trigger team_invites_limit before insert on team_invites
    for each row execute function team_invites_limit();

-- The team key of the current epoch, wrapped to one active member's recipient.
create table team_keys (
    team_id uuid not null,
    user_id uuid not null references users (user_id) on delete cascade,
    epoch bigint not null constraint team_keys_epoch_check check (epoch >= 1),
    wrapped text not null constraint team_keys_wrapped_check check (length(wrapped) between 1 and 8192),
    primary key (team_id, user_id),
    foreign key (team_id, user_id) references team_members (team_id, user_id) on delete cascade
);

-- One account shared to one member: age ciphertext to that member's recipient.
create table team_shares (
    team_id uuid not null,
    share_id uuid not null,
    member_id uuid not null references users (user_id) on delete cascade,
    scope text not null constraint team_shares_scope_check check (scope in ('all', 'members')),
    body text not null constraint team_shares_body_check check (length(body) between 1 and 65536),
    version bigint not null default 1 constraint team_shares_version_check check (version >= 1),
    updated_at timestamptz not null default now(),
    primary key (team_id, share_id, member_id),
    foreign key (team_id, member_id) references team_members (team_id, user_id) on delete cascade
);
create index team_shares_member on team_shares (member_id);

-- 100 shared accounts (distinct share_id) per team. Another member's row of a share is not new.
create function team_shares_limit() returns trigger language plpgsql as $$
begin
    perform 1 from teams where team_id = new.team_id for no key update;
    if (select count(distinct share_id) from team_shares where team_id = new.team_id) >= 100
       and not exists (select 1 from team_shares where team_id = new.team_id and share_id = new.share_id) then
        raise exception 'a team shares at most 100 accounts'
            using errcode = 'check_violation', constraint = 'team_shares_limit';
    end if;
    return new;
end
$$;

create trigger team_shares_limit before insert on team_shares
    for each row execute function team_shares_limit();

-- Team-scoped usage rows, sealed to the team key: the same rules as sync_rows.
create table team_rows (
    team_id uuid not null references teams (team_id) on delete cascade,
    kind text not null constraint team_rows_kind_check check (kind in ('usage')),
    key text not null default '' constraint team_rows_key_check check (key ~ '^[0-9a-f]{0,64}$'),
    body text not null constraint team_rows_body_check check (length(body) between 1 and 262144),
    version bigint not null default 1 constraint team_rows_version_check check (version >= 1),
    updated_at timestamptz not null default now(),
    primary key (team_id, kind, key)
);

-- 500 rows per team.
create function team_rows_limit() returns trigger language plpgsql as $$
begin
    perform 1 from teams where team_id = new.team_id for no key update;
    if (select count(*) from team_rows where team_id = new.team_id) >= 500
       and not exists (select 1 from team_rows
                       where team_id = new.team_id and kind = new.kind and key = new.key) then
        raise exception 'a team holds at most 500 rows'
            using errcode = 'check_violation', constraint = 'team_rows_limit';
    end if;
    return new;
end
$$;

create trigger team_rows_limit before insert on team_rows
    for each row execute function team_rows_limit();
