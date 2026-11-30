-- Queue the Agent's clone cleanup as soon as a task is closed (done/rejected) or deleted, also when
-- its run already ended (succeeded/failed/cancelled), not only while it is live or paused.
-- agent_cleaned_at: the Agent acknowledged the cleanup, so the task is not queued again; reset on
-- the next claim (a reopened task gets a new clone).
ALTER TABLE todos ADD COLUMN agent_cleaned_at TIMESTAMPTZ;

-- Closed tasks left behind before this change: remove their clones only ('keep' leaves branch and PR).
UPDATE todos SET agent_cleanup='keep'
WHERE agent_cleanup IS NULL AND agent_attempts > 0
  AND agent_state NOT IN ('claimed','running','paused')
  AND (deleted_at IS NOT NULL OR status IN ('done','rejected'));
