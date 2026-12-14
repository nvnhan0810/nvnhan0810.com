CREATE TABLE blog_posts (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES identity_users(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    short_description TEXT NOT NULL DEFAULT '',
    body TEXT NOT NULL,
    tags TEXT[] NOT NULL DEFAULT '{}',
    visibility TEXT NOT NULL CHECK (visibility IN ('public','private')),
    status TEXT NULL CHECK (status IN ('draft','published')),
    share_token TEXT NULL UNIQUE,
    share_expires_at TIMESTAMPTZ NULL,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    CHECK ((visibility = 'public' AND status IS NOT NULL) OR (visibility = 'private' AND status IS NULL)),
    CHECK (visibility = 'private' OR (share_token IS NULL AND share_expires_at IS NULL)),
    CHECK ((share_token IS NULL) = (share_expires_at IS NULL))
);
CREATE INDEX blog_posts_visibility_status_created_idx ON blog_posts (visibility, status, created_at DESC);
CREATE INDEX blog_posts_tags_idx ON blog_posts USING GIN (tags);
