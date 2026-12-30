CREATE TABLE foreign_topic_steps (
    id BIGSERIAL PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES identity_users(id) ON DELETE CASCADE,
    topic TEXT NOT NULL,
    level TEXT NOT NULL CHECK (level IN ('easy', 'medium', 'hard')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX foreign_topic_steps_user_idx ON foreign_topic_steps (user_id);

CREATE TABLE foreign_topic_step_items (
    id BIGSERIAL PRIMARY KEY,
    step_id BIGINT NOT NULL REFERENCES foreign_topic_steps(id) ON DELETE CASCADE,
    vocabulary_id BIGINT UNIQUE REFERENCES foreign_vocabularies(id) ON DELETE CASCADE,
    phrase_id BIGINT UNIQUE REFERENCES foreign_phrases(id) ON DELETE CASCADE,
    CHECK (num_nonnulls(vocabulary_id, phrase_id) = 1)
);
CREATE INDEX foreign_topic_step_items_step_idx ON foreign_topic_step_items (step_id);

-- Attempts outlive their step so points and streak are never lost.
CREATE TABLE foreign_topic_attempts (
    id BIGSERIAL PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES identity_users(id) ON DELETE CASCADE,
    step_id BIGINT REFERENCES foreign_topic_steps(id) ON DELETE SET NULL,
    attempt_number INTEGER NOT NULL,
    state JSONB NOT NULL,
    total INTEGER NOT NULL,
    correct INTEGER NOT NULL DEFAULT 0,
    score INTEGER,
    passed BOOLEAN NOT NULL DEFAULT FALSE,
    points INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    completed_at TIMESTAMPTZ
);
CREATE INDEX foreign_topic_attempts_user_idx ON foreign_topic_attempts (user_id);
CREATE INDEX foreign_topic_attempts_step_idx ON foreign_topic_attempts (step_id);
CREATE UNIQUE INDEX foreign_topic_attempts_open_idx ON foreign_topic_attempts (user_id)
    WHERE completed_at IS NULL;
