-- Two more sync row kinds for the accounts of tools other than Claude Code (docs/gemini-plan.md):
-- `provider-account` (settings such as an alias) and `provider-credential` (a Gemini API key or
-- Vertex project, end-to-end encrypted like every body). Which tool a row belongs to is inside the
-- encrypted body, so the server does not learn which tools a user has.
--
-- Additive: every existing row stays valid. Rollback: delete the rows of the two kinds, then put
-- back the constraint of 0003_sync.sql.

alter table sync_rows drop constraint sync_rows_kind_check;
alter table sync_rows add constraint sync_rows_kind_check
    check (kind in ('keyring', 'settings', 'app-prefs', 'account', 'credential', 'profiles', 'usage',
                    'provider-account', 'provider-credential'));
