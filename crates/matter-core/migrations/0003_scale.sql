-- Prefix indexes keep search fast while a word is still being typed.
DROP TABLE content_fts;
CREATE VIRTUAL TABLE content_fts USING fts5(
  text, content='extracted_content', content_rowid='object_id',
  tokenize="unicode61 remove_diacritics 2", prefix='2 3'
);
INSERT INTO content_fts(content_fts) VALUES ('rebuild');

-- Sum of the confidence of an object's connections. The graph ranks every file
-- by it, which would otherwise mean reading every connection each time.
ALTER TABLE objects ADD COLUMN strength REAL NOT NULL DEFAULT 0;
UPDATE objects SET strength = (
  SELECT coalesce(sum(r.confidence), 0) FROM relationships r
  WHERE (r.source_id = objects.id OR r.target_id = objects.id) AND r.type <> 'belongs_to');
CREATE TRIGGER relationships_added AFTER INSERT ON relationships WHEN new.type <> 'belongs_to' BEGIN
  UPDATE objects SET strength = strength + new.confidence WHERE id IN (new.source_id, new.target_id);
END;
CREATE TRIGGER relationships_removed AFTER DELETE ON relationships WHEN old.type <> 'belongs_to' BEGIN
  UPDATE objects SET strength = strength - old.confidence WHERE id IN (old.source_id, old.target_id);
END;
CREATE TRIGGER relationships_weighed AFTER UPDATE OF confidence ON relationships WHEN new.type <> 'belongs_to' BEGIN
  UPDATE objects SET strength = strength + new.confidence - old.confidence WHERE id IN (new.source_id, new.target_id);
END;
