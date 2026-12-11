-- Share labels (docs/team-shares-web-plan.md): one per shared account, so the web Team page can
-- name what a team shares without opening a share body (which holds the token). A label is age
-- ciphertext to the team key of `epoch`, of {v, shareId, kind, email, org, alias, sharedBy}: no
-- token. The server stores ciphertext only.
--
-- team_shares has no parent row per share, so nothing can cascade from a share to its label. A
-- label goes instead when the last row of its share goes (the trigger below: unshare, removing a
-- member, a replaced recipient), when the team goes, and when a new epoch wipes every label
-- (internal/teams writeKeys). The API writes a label only for a share that has a row, so a team
-- holds at most as many labels as shares (100, team_shares_limit) and needs no cap of its own.
--
-- Additive. Rollback: drop the table and the function.

create table team_share_labels (
    team_id uuid not null references teams (team_id) on delete cascade,
    share_id uuid not null,
    epoch bigint not null constraint team_share_labels_epoch_check check (epoch >= 1),
    label text not null constraint team_share_labels_label_check check (length(label) between 1 and 8192),
    version bigint not null default 1 constraint team_share_labels_version_check check (version >= 1),
    updated_at timestamptz not null default now(),
    primary key (team_id, share_id)
);

-- The last row of a share is gone: so is its label.
create function team_share_labels_orphan() returns trigger language plpgsql as $$
begin
    delete from team_share_labels l
        where l.team_id = old.team_id and l.share_id = old.share_id
          and not exists (select 1 from team_shares s
                          where s.team_id = old.team_id and s.share_id = old.share_id);
    return null;
end
$$;

create trigger team_share_labels_orphan after delete on team_shares
    for each row execute function team_share_labels_orphan();
