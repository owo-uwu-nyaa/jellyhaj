-- Add migration script here
create table config(
       config_name text primary key,
       val text not null,
       version integer not null
) strict;
