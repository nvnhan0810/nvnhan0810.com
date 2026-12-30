# Foreign module

Rust/Axum module mounted by API Gateway at `/foreign`.

`GET /foreign/` returns a public demo response:

```json
{ "module": "foreign", "message": "Foreign API is ready." }
```

Layers: `domain`, `application`, `infrastructure`, `presentation/http`.
Dictionary, owned vocabulary, Quiz, four Word Games, media/transcripts and profile history are implemented. Legacy database import has been removed.

Run through the existing API Gateway with its normal Identity/DB configuration:

```sh
cd backend
cargo run --locked -p api-gateway
curl http://localhost:8080/foreign/
```

Use the exposed gateway port if running through Docker or port forwarding.

## Read-only lookup

`GET /foreign/dictionary?q=hello` requires an Identity Bearer token with profile
scope, active grant and valid user; returns an array of dictionary entries
with `word`, `phonetic`, `phonetics` and `meanings` (provider `partOfSpeech`,
definitions/examples/synonyms/antonyms). It tries dictionaryapi.dev → freedictionaryapi.com → api.suvankar.cc;
lookup itself does not write the DB. Separate vocabulary endpoints save/list owned words; editing remains unimplemented.

Errors: 400 `invalid_word`, 404 `word_not_found`, 502 `dictionary_unavailable`,
503 `dictionary_busy`. Missing `q` is rejected by Axum's query extractor.
Input: 1–100 ASCII bytes after trimming, letters/spaces/apostrophes/hyphens.
Provider: HTTPS fixed host, explicit `foreign-dictionary/1.0` User-Agent and JSON
Accept header, no redirects, 3-second timeout per provider, 2 MiB response limit,
8 concurrent requests; gateway rate limiting still applies. No persistent cache.

Validation: `cargo test --locked -p foreign`, `cargo check --locked -p api-gateway`.
Live provider/audio and browser testing remain deployment checks.

Unavailable upstreams cool down for 15 minutes (429: 1 hour), in process memory.
Not-found also falls through to the next provider. If any provider is unavailable
and none returns a result, respond 502 rather than claim a definitive 404.
Provider contracts 2/3 are ported from legacy Laravel adapters, covered by fixtures;
live production verification remains outstanding. Auth errors preserve HTTP status.

## Foreign features

Foreign giữ các page mobile từ source Vue cũ; các override bố cục laptop/tablet bắt đầu tại 768px. Vocabulary có list, page detail, phát âm, xóa và chỉnh meanings qua JSON tại Lookup. Quiz và Scramble/Wordle/Hangman/Word Search nằm cùng hub; server giữ đáp án, round ID, chấm điểm và lịch sử. Media có YouTube preview/player, fetch captions, transcript editor/sync và mark listened. Profile có thống kê, lịch sử, theme và logout qua Identity.

API JSON `GET /foreign/pages?path=...`, `POST /foreign/actions` và `POST /foreign/media/preview` dùng Bearer Identity, owner lấy từ token. Public dictionary/save/list API hiện có vẫn giữ. Không có thông báo, admin hay AI/Listening assessment.

Đã bỏ command/API/cấu hình import DB cũ. Migration đã deploy được giữ nguyên checksum; migration mới xóa bảng import và thêm schema tính năng. Không tự chuyển dữ liệu hoặc chạy DB production.

## Topic and level

Saved words and phrases have an optional `topic` (`daily-life`, `food`, `travel`, `work`, `technology`, `education`,
`health`, `nature`, `people`, `entertainment`, `society`, `other`) and `level` (`easy`, `medium`, `hard`). Both live in
the JSONB entry; page responses return them as `null` when unset.

`POST /foreign/actions` with path `/home/lookup/save` accepts `data.topic` and `data.level` for words, phrases and each
nested `data.phrases[]` item. An omitted or `null` field keeps the value currently in effect; other values are rejected
with `invalid_topic` / `invalid_level`.

Both endpoints below require a Bearer token and only see the caller's items.

- `GET /foreign/vocabularies/unclassified?limit=50` (default 50, clamped to 1..100) returns
  `{"items":[{"kind":"word|phrase","id":1,"word":"..."}],"total":12}`: items without a topic, words first then phrases,
  each by id. `total` is not capped by `limit`. Word and phrase ids are independent.
- `POST /foreign/vocabularies/classify` with `{"items":[{"kind":"word","id":1,"topic":"food","level":"easy"}]}`
  (1–100 items, all fields required) returns `{"updated":n}` in one transaction. Words are written to the user's entry
  override, not the shared dictionary. Errors are `{"error":code}`: 400 `invalid_items`, `invalid_topic`,
  `invalid_level`; 404 `not_found` if any id is missing or owned by another user (nothing is updated).

## Transcript queue: Apalis + PostgreSQL

API requests publish typed `TranscriptTask` jobs to PostgreSQL. All backend consumers,
including transcript and Telegram alerts, run through `console queue:work`. The API
never starts a transcript consumer. See [shared queue setup](../../README.md#backend-queue-postgresql--supervisor).

Run `migrate up` before starting API or queue processes. Apalis owns the `apalis`
schema, task acknowledgements, heartbeats and orphan recovery. Both processes use
identical DB_* configuration; Redis is no longer required. Separate databases
isolate deployment environments.

Foreign dispatch configuration remains in `src/config.rs`: all transcript jobs use
`default` (`backend:queue:default`), shared with other backend jobs. The transport
carries kind `foreign.transcript`; the shared registry selects the handler.
Automatic work uses normal priority and manual Fetch captions uses high priority,
as job attributes in the same queue. Two consumers serve each channel, batch size
is 1, and failures retry twice with 30/60-second backoff (three total attempts).
`QueueConfig.channels` defaults to empty: list only additional module channels;
`default` always exists. A custom dispatch channel must be explicitly declared.
The API does not start consumers; use the shared `console queue:work` command.

Caption fetching first reads the public watch-page track. If that track is empty
or unusable, it requests fresh track metadata from YouTube's public player endpoint
and retries the timedtext request as JSON3. The player key comes from the watch
page, separately from `GOOGLE_API_KEY`. The entire fetch is capped at 45 seconds.
An empty response for an existing track is reported as a fetch failure, rather
than claiming the video has no subtitles.

Queue workers log job start/completion/failure and attempts. Transcript logs also
include media ID, task ID, fallback attempts and the number of segments written;
signed caption URLs and caption text are not logged. A running `queue:work` process
must be restarted after worker code changes (API hot reload does not restart it).
After deploying the fix, use Fetch captions to retry media with failed jobs.

Media JSON records the task token and visible status/error. Manual edits and newer
requests fence stale results. The job and media task token are committed in one PostgreSQL transaction.
Media creation precedes dispatch; dispatch errors propagate to the request, and
Fetch captions can retry the saved media. Existing videos can be queued using Fetch captions; no
historical backfill is run automatically.

The shared command handles SIGINT/SIGTERM and drains transcript workers for up to
60 seconds before closing the shared PostgreSQL pool. There is no public queue
dashboard.

## Saved YouTube channels

Open Listen → YouTube channels (`/youtube/channels` in the Foreign app).
Save a channel URL, `@handle`, channel ID, or legacy `/user/name` URL.
Each user owns their channel list (up to 20 channels); removing a channel keeps
videos already saved in listening. Browse all saved channels or filter one channel,
with Previous/Next pagination (50 entries per page). Shorts and live streams are excluded using the channel Videos-tab playlist
(`UULF`); private/deleted entries are omitted. Existing channels use this playlist
automatically without re-saving. Listening videos show Saved and link to their media detail page.
Adding a video uses the existing transcript queue. Duplicate imports, including
simultaneous imports through the manual YouTube form, reuse the user's existing
media record. Historical duplicates remain intact.

The Channels page also offers an optional maximum-duration filter. It defaults to
Off with a 15-minute limit, editable from 1 to 1440 minutes. Settings are remembered
in browser local storage. The enabled limit is sent as `max_duration_seconds` on
every video request; the backend excludes longer videos and videos with unknown
or invalid durations. Videos exactly at the limit remain visible. Switching the
filter or changing its limit restarts pagination from page one. Cursors are bound
to the active duration limit. Skipped entries still advance the upstream cursor;
a filtered page can contain fewer than 50 videos or be empty while Next remains
available. No extra pages are scanned automatically, keeping upstream calls bounded.

Setup:

1. Enable **YouTube Data API v3** in a Google Cloud project and create an API key.
2. Set `GOOGLE_API_KEY` in `backend/.env` or the API process environment. Restrict
   the key to YouTube Data API v3 (and server IPs when available). Never put it in
   frontend/Vite variables. Restart the API after changing the key.
3. Apply backend migrations using `cargo run --locked -p console --bin migrate -- up` before
   serving these endpoints. Start the shared queue worker for captions as usual.

The catalog uses `channels.list`, `playlistItems.list` on the Videos-tab playlist,
and `videos.list` to validate selected videos: 1 quota unit per request, with a
default shared allowance of 10,000 units/project/day for these endpoints. An
all-channel page makes one request per active channel plus one batched `videos.list`
request for durations of the displayed videos; a single-channel page makes two
requests when it has videos. Empty pages do not fetch durations. Adding a video makes one validation request. No `search.list` calls or
paid third-party services are used. Quota is shared by all users; exhaustion shows
a retry-later message. See [Google's quota table](https://developers.google.com/youtube/data/determine_quota_cost).

Authenticated endpoints:

- `GET/POST /foreign/youtube/channels` (`POST`: `{ "url": "@handle" }`).
- `DELETE /foreign/youtube/channels/{channel_id}`.
- `GET /foreign/youtube/videos?channel_id=...&cursor=...&max_duration_seconds=...`
  (all optional; omit `max_duration_seconds` to disable duration filtering).
- `POST /foreign/youtube/videos/{video_id}/listening` with
  `{ "difficulty": "beginner|intermediate|advanced" }`.

Cursors retain each channel's upstream page token and consumed offset. Changing
the channel filter resets pagination. Refresh starts at the newest uploads;
upstream playlist changes can shift an in-progress browse session. If channels
change in another tab, refresh to reset an expired cursor. The key is only sent
to fixed Google HTTPS endpoints with timeouts and bounded responses.
Live Google API and PostgreSQL migration checks require a configured deployment;
unit/component tests use fixtures and do not call YouTube.

The Videos-tab playlist ID is derived as `UULF` + the channel ID without `UC`.
This is a YouTube convention rather than a documented Data API guarantee.
Missing Videos-tab playlists return an empty list; the API never falls back to
mixed uploads containing Shorts. Pagination from the previous mixed-upload
catalog expires; refresh once after upgrading to start video-only pagination.

Video pages request YouTube's maximum `maxResults=50`; duration details are fetched
in one batch for those up to 50 videos. Changing page size invalidates old cursors;
reload the Channels page once after upgrading to restart pagination.

## Quiz/game word reviews and memory

Quiz, Scramble, Wordle, Hangman and Word Search use one selected dictionary sense
per word. An animated result dialog shows the word, phonetic, selected definition and up to two
examples attached to that definition. Word Search reveals/reviews each found word.
Examples returned as strings or text/example objects are preserved. Word-level
examples are used only for a single-sense entry or an explicit matching
`definition_ref`. Missing examples show an empty state instead of using a sentence
from another meaning. All result dialog copy is English; it supports keyboard
focus, mobile scrolling and reduced motion.

`POST /foreign/actions` accepts the usual round ID with path `/home/quiz/rate`
or `/home/puzzle/{mode}/rate`, method `POST`, and data
`{"vocabulary_id":123,"level":1}`. Only words already revealed in that user's
current round may be rated. Ratings do not score another attempt. The result dialog
saves without remounting the current game, then automatically advances after the
memory choice succeeds. Each new round requires a fresh choice; an old memory
level does not count as reviewing this round. Word Search returns to the same grid
after each rating and advances only after its final found word is rated. Ratings
persist across activities. The server rejects `next` (and the next Word Search
`find`) while any revealed word is awaiting a memory choice.

| Level | Label | Initial sampling weight |
| --- | --- | --- |
| 1 | Forgot it | 6 |
| 2 | Still learning | 3 |
| 3 | Almost there | 0.4, increasing to 1 over 7 days |
| 4 | Know it | 0.08, increasing to 1 over 30 days |
| Unrated | — | 4 |

Weights are relative, not guaranteed appearance percentages or fixed review dates.
Selection samples without replacement within a round and keeps every level
eligible. Across activities, each word rotates through its least-used meanings;
ties are random. Meaning counts increase when a new round presents that word,
not for distractor options, repeated answers or rating changes.

Run migration `20261105000001_vocabulary_memory` before starting the updated API.
It adds `foreign_vocabulary_memory`, tied to the owner's saved vocabulary with
cascade deletion; existing words start unrated. No existing migration is changed.

## Vocabulary enrichment (`foreign:enrich-vocabulary`)

Run from `backend` with the usual `DB_*` configuration and a logged-in `agy` CLI on PATH.

```sh
# Preview up to 50 incomplete words without AI calls or database writes
cargo run --locked -p console --bin console -- foreign:enrich-vocabulary --dry-run --limit 50

# Process a small batch first
cargo run --locked -p console --bin console -- foreign:enrich-vocabulary --batch-size 5 --limit 5

# Process all remaining incomplete entries, 20 words per AI call by default
cargo run --locked -p console --bin console -- foreign:enrich-vocabulary
```

`--batch-size` accepts 1–50 words. `--limit` caps the total number of selected words.
The command selects shared `foreign_dictionary_entries` missing a CEFR level (A1–C2),
a topic group, or a Vietnamese translation for any nonempty English definition.
It stores classifications in `metadata.level` and `metadata.group`, and translations in
`payload.meanings[].definitions[].definition_vi`. Missing, null and blank strings are eligible.
Existing values, personal `entry_override` data and memory ratings are preserved.
No migration is required. Topic learning and the unclassified list use the existing
`metadata.group` as a fallback when a saved word has no valid topic. The 37 dictionary
groups map to the 12 learning topics. A1/A2 map to easy, B1/B2 to medium and C1/C2
to hard. An existing valid topic retains its original classification. Unknown groups
and phrases without a topic remain available for manual classification. Previously
enriched words are picked up when Topics is opened, without another AI call.
The vocabulary API does not expose the raw metadata fields.

Each batch sends dictionary words, classifications, untranslated definitions and short example
context to `agy`. The CLI must support `--json-schema` and JSON structured output.
The command validates IDs, classification values and translation counts before writing a
batch in a transaction. Concurrently edited entries are skipped. A failed batch stops the
run and previously committed batches remain saved. Rerun the command to resume.

## Listening exams

Migration `20261207000001_media_exams` adds `foreign_media.transcript_verified_at`, `foreign_media_exams`,
`foreign_exam_requests` (one pending/running request per media) and the single-row `foreign_exam_generator_state`.
The generator is a separate component; these endpoints only expose and queue its data. Everything is scoped to the
authenticated owner, and another user's media or exam returns 404.

`GET /foreign/pages?path=...`
- `/home/media`: each item also has `transcript_verified_at` (RFC3339 or null) and `exam_count`.
- `/home/media/{id}`: `{item, exams:[{id,level,source,question_count,created_at}], exam_request}`. `exam_request` is the
  newest pending/running request, or a failed one newer than the newest exam; otherwise `null`.
- `/home/media/{id}/exams/{examId}`: `{item, exam:{id,level,source,created_at,questions}}`. Questions are returned as stored:
  `{type: vocabulary|context|detail|paraphrase, prompt, options[4], answer 0..3, explanation}`.

`POST /foreign/actions` (`{path, method, data}`, returns `{redirect}`)
- `POST /home/media/{id}/verify-transcript`: marks verified (keeps the first timestamp); 400 `Transcript is empty` if blank.
- `DELETE /home/media/{id}/verify-transcript`: clears the mark. Editing the transcript does not clear it.
- `POST /home/media/{id}/exams` with `{"level":"easy|medium|hard"}`: queues a request. 400 `Invalid exam level`,
  `Transcript is not verified` or `Exam generation already in progress`.
- `DELETE /home/media/{id}/exams/{examId}`: deletes the exam.

### Exam generator (`foreign:generate-exams`)

A console command, run from cron on the VM; the web server never shells out. The VM must have a logged-in `claude` CLI
(`claude -p --output-format json`, prompt on stdin).

```
*/10 * * * * <console> foreign:generate-exams
```

Manual requests (queued from the UI) are picked up within about 10 minutes, at any hour. Scheduled generation only runs
when local time is inside `FOREIGN_EXAM_WINDOW` (default 02:00-05:00, `FOREIGN_EXAM_UTC_OFFSET_HOURS` default 7).
`--dry-run` prints the media and level the scheduler would pick, without calling the model.

Scheduled selection (all users, verified non-empty transcripts, no pending/running request):
1. media with no exam, oldest `transcript_verified_at` first;
2. otherwise one of the 5 media with the fewest exams, longest since last listened (never listened first), chosen at random.
The level is the one with the fewest exams for that media; ties go to the media difficulty
(beginner→easy, intermediate→medium, advanced→hard), then easy, medium, hard. Scheduled exams have `source='cron'`.

Safety: one run at a time (`pg_try_advisory_lock`), stale `running` requests (30 min) go back to `pending`, at most
`FOREIGN_EXAM_MAX_PER_RUN` model calls per run with `FOREIGN_EXAM_MIN_INTERVAL_SECS` between them, and scheduled exams
stop at `FOREIGN_EXAM_MAX_PER_DAY` per 24 hours. When the CLI reports a rate/usage/token/quota limit the generator sets
`paused_until` (now + `FOREIGN_EXAM_COOLDOWN_MINUTES`) and `last_error`, puts the current request back to `pending`
and stops; later runs exit until the pause ends. Invalid output, timeouts and other failures mark the request `failed`.

| Key | Default |
|---|---|
| `FOREIGN_EXAM_CLAUDE_BIN` | `claude` |
| `FOREIGN_EXAM_CLAUDE_MODEL` | unset (CLI default) |
| `FOREIGN_EXAM_TIMEOUT_SECS` | 300 |
| `FOREIGN_EXAM_MAX_PER_RUN` | 3 |
| `FOREIGN_EXAM_MIN_INTERVAL_SECS` | 60 |
| `FOREIGN_EXAM_MAX_PER_DAY` | 20 |
| `FOREIGN_EXAM_COOLDOWN_MINUTES` | 360 |
| `FOREIGN_EXAM_WINDOW` | `02:00-05:00` |
| `FOREIGN_EXAM_UTC_OFFSET_HOURS` | 7 |

Invalid values make the command fail at startup.

## Topic learning

Words and phrases with a topic are grouped into steps of at most six items of
the same topic and level (a missing level counts as `medium`). Steps are ordered
easy, medium, hard, then by age, and are synchronised whenever they are read or
started: new or reclassified items join a not-yet-passed step with room, passed
steps never receive items, and empty steps are removed. Items without a topic do
not take part.

All endpoints require a bearer token; errors are `{"error": "<code>"}`.

| Endpoint | Purpose |
| --- | --- |
| `GET /foreign/topics` | Streak, points, unclassified count and per-topic progress |
| `GET /foreign/topics/{topic}` | Steps with status, best score, strength and attempts |
| `GET /foreign/topics/{topic}/steps/{step_id}` | Flash cards of an unlocked step |
| `POST /foreign/topics/{topic}/steps/{step_id}/attempts` | Start a quiz (replaces the unfinished one) |
| `POST /foreign/topic-attempts/{attempt_id}/answers` | Answer `{"question": 0, "option": 2}` |

Error codes: `topic_not_found`, `step_not_found`, `attempt_not_found` (404),
`step_locked` (403), `not_enough_words`, `already_answered`,
`attempt_completed` (409) and `invalid_answer` (400).

- **Status:** `passed` once any attempt passed (never locked again),
  `available` when every earlier step is passed, otherwise `locked`.
- **Quiz:** one question per item, alternating word-to-meaning and
  meaning-to-word, four distinct options. A wrong answer on a word sets its
  memory level to Forgot.
- **Score:** `floor(correct * 100 / total)`; 80 passes. Each correct answer is
  worth 10 points on the first completion of a step, 8 on the second and 5
  afterwards, plus 10 for a perfect quiz. Failed attempts still earn points.
- **Strength:** the latest score of a passed step, minus 10 for every started
  three days beyond seven days without practice; below 60 it needs review.
  Unpassed steps are 0 and topic progress is the average.
- **Streak:** consecutive Asia/Ho_Chi_Minh days with a completed attempt,
  still current if the last one was yesterday.
