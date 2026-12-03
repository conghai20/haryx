-- Account mail (welcome, new sign-in, machine signed out, deletion warnings).
--
-- users.email is the token's verified email, refreshed by every request that carries a different
-- one, and gone with the user (on delete cascade does the rest). It is null when the token has no
-- verified email: such a user gets no mail. locale picks the mail's language.
alter table users
    add column email text constraint users_email_check
        check (char_length(email) between 3 and 254 and email ~ '^[^[:space:][:cntrl:]<>@]+@[^[:space:][:cntrl:]<>@]+$'),
    add column locale text not null default 'vi' constraint users_locale_check check (locale in ('vi', 'en')),
    -- The deletion warnings already queued for the current idle stretch: 0 none, 1 the 30-day
    -- one, 2 the 7-day one. A request that moves last_seen sets it back to 0.
    add column retention_warned smallint not null default 0
        constraint users_retention_warned_check check (retention_warned between 0 and 2);

-- The Keycloak sessions of haryx-cli (the apps and the CLI) seen so far, so a new one is a new
-- sign-in. Seeded with the sessions machines already know, so an existing machine is not news.
create table seen_sessions (
    session_id text primary key constraint seen_sessions_session_check check (session_id <> ''),
    user_id uuid not null references users (user_id) on delete cascade,
    first_seen timestamptz not null default now()
);
create index seen_sessions_user on seen_sessions (user_id);
insert into seen_sessions (session_id, user_id)
    select session_id, user_id from machines on conflict do nothing;

-- Mail waiting to be sent. It holds no address: the worker reads users.email when it sends, so a
-- deleted user's mail goes with them. data is what the mail names (machine, sign-in time).
create table mail_outbox (
    id bigint generated always as identity primary key,
    user_id uuid not null references users (user_id) on delete cascade,
    kind text not null constraint mail_outbox_kind_check
        check (kind in ('welcome', 'new_sign_in', 'machine_signed_out', 'retention_30d', 'retention_7d')),
    data jsonb not null default '{}',
    created_at timestamptz not null default now(),
    send_after timestamptz not null default now(),
    attempts int not null default 0
);
create index mail_outbox_due on mail_outbox (send_after);
