-- 1 when the process ended right at `ended`, not only some time after it.
ALTER TABLE session ADD COLUMN exact INTEGER NOT NULL DEFAULT 0;
