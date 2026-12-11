-- More account mail (docs/roadmap.md, "HaryX account and sync"): privacy receipts, the first upload
-- of a sign-in session, the privacy policy notice, and release mail, the one mail a user opts in to.
--
-- Additive: every existing row stays valid. Rollback: delete the outbox rows of the five new kinds,
-- the mail_releases consents and events and the events of source mail, drop the new columns and
-- release_announced, then put back the constraints of 0004_consents.sql and 0006_mail.sql.

-- Release mail is a consent like the others, off until granted, with nothing to erase when it is
-- withdrawn. `mail` is the one-click unsubscribe link in a release mail.
alter table consents drop constraint consents_purpose_check;
alter table consents add constraint consents_purpose_check
    check (purpose in ('sync', 'machines', 'mail_releases'));
alter table consent_events drop constraint consent_events_purpose_check;
alter table consent_events add constraint consent_events_purpose_check
    check (purpose in ('sync', 'machines', 'mail_releases'));
alter table consent_events drop constraint consent_events_source_check;
alter table consent_events add constraint consent_events_source_check
    check (source in ('cli', 'macos', 'windows', 'web', 'sso', 'mail'));

alter table mail_outbox drop constraint mail_outbox_kind_check;
alter table mail_outbox add constraint mail_outbox_kind_check
    check (kind in ('welcome', 'new_sign_in', 'machine_signed_out', 'retention_30d', 'retention_7d',
                    'consent_withdrawn', 'sync_reset', 'first_upload', 'policy_changed', 'release'));

alter table users
    -- The privacy policy version this user was last told about, so each version is mailed once.
    add column policy_notified text,
    -- The release mail's unsubscribe link: 64 hex characters, two random UUIDs without their
    -- dashes. The first half finds the user, the second is compared in constant time (a lookup on
    -- the whole token would leak, through its timing, how much of a guess was right).
    add column unsubscribe_token text not null
        default replace(gen_random_uuid()::text || gen_random_uuid()::text, '-', '')
        constraint users_unsubscribe_token_check check (unsubscribe_token ~ '^[0-9a-f]{64}$');
create unique index users_unsubscribe_selector on users (left(unsubscribe_token, 32));

-- When a sign-in session first uploaded sync data. Sessions of users who already have sync data
-- are marked, so the first upload after this migration is not news for a machine already syncing.
alter table seen_sessions add column first_upload_at timestamptz;
update seen_sessions set first_upload_at = first_seen
    where user_id in (select user_id from sync_rows union select user_id from profile_files);

-- The latest release that was announced: one row, written by the hourly sweep. With no row the
-- sweep only records the current release, so a first deploy mails nobody about an old one.
create table release_announced (
    one boolean primary key default true constraint release_announced_one check (one),
    tag text not null constraint release_announced_tag_check check (tag <> ''),
    at timestamptz not null default now()
);
