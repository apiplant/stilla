-- Edit links (doc 12): guests with the link may change documents and add
-- files in what was shared (`edit`), or only open them (`read`).
ALTER TABLE stilla_share_link ADD COLUMN mode text NOT NULL DEFAULT 'read' CHECK (mode IN ('read', 'edit'));
