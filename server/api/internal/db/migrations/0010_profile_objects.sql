-- Profile files move to object storage (SeaweedFS, through its S3 gateway): Postgres keeps which
-- files a user has and their size, the store keeps the bytes. Files stored here before are dropped
-- (the owner's call); clients push them again.
delete from profile_files;
alter table profile_files drop column body;
alter table profile_files add column bytes bigint not null
    constraint profile_files_size_check check (bytes between 0 and 1073741824);

-- Objects whose row is gone (a delete, a consent withdrawal, a deleted user) wait here until the
-- API's sweeper removes them from the store. No foreign key: the user row may be gone too.
create table profile_trash (
    user_id uuid not null,
    name_hmac text not null,
    queued_at timestamptz not null default now(),
    primary key (user_id, name_hmac)
);

create function profile_files_trash() returns trigger language plpgsql as $$
begin
    insert into profile_trash (user_id, name_hmac) values (old.user_id, old.name_hmac)
        on conflict do nothing;
    return old;
end
$$;

create trigger profile_files_trash after delete on profile_files
    for each row execute function profile_files_trash();
