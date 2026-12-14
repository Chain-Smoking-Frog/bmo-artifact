ALTER TABLE public.searches ADD COLUMN inline_picture boolean NOT NULL DEFAULT false;

UPDATE public.searches s SET inline_picture = true
  WHERE s.kind = 'page' AND EXISTS (
    SELECT 1 FROM public.search_findings f
      WHERE f.search_id = s.id AND f.text ~ '(^|\n)!\[[^\n]*\]\(picture-[0-9]+\.[^)\n]*\)'
  );
