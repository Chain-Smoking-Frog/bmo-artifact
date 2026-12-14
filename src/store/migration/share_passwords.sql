ALTER TABLE public.web_search_shares ADD COLUMN password_hash text NULL;
ALTER TABLE public.web_search_shares ADD COLUMN password_set_at bigint NULL;
