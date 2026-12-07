ALTER TABLE foreign_media ADD COLUMN transcript_verified_at TIMESTAMPTZ NULL;

CREATE TABLE foreign_media_exams(
  id BIGSERIAL PRIMARY KEY,
  media_id BIGINT NOT NULL REFERENCES foreign_media(id) ON DELETE CASCADE,
  user_id UUID NOT NULL,
  level TEXT NOT NULL CHECK (level IN ('easy','medium','hard')),
  source TEXT NOT NULL CHECK (source IN ('manual','cron')),
  questions JSONB NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX ON foreign_media_exams(media_id);

CREATE TABLE foreign_exam_requests(
  id BIGSERIAL PRIMARY KEY,
  media_id BIGINT NOT NULL REFERENCES foreign_media(id) ON DELETE CASCADE,
  user_id UUID NOT NULL,
  level TEXT NOT NULL CHECK (level IN ('easy','medium','hard')),
  status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','running','done','failed')),
  error TEXT NULL,
  exam_id BIGINT NULL REFERENCES foreign_media_exams(id) ON DELETE SET NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX foreign_exam_requests_active ON foreign_exam_requests(media_id) WHERE status IN ('pending','running');

CREATE TABLE foreign_exam_generator_state(
  id SMALLINT PRIMARY KEY CHECK (id=1),
  paused_until TIMESTAMPTZ NULL,
  last_error TEXT NULL,
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
INSERT INTO foreign_exam_generator_state(id) VALUES (1);
