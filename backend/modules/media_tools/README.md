# media_tools

Extract and trim audio/video clips from YouTube and Facebook links.
Mounted by the API gateway at `/media-tools`.

- `POST /media-tools/info` — body `{"url"}` → `{title, duration_ms, thumbnail_url, video_id, platform}`
- `POST /media-tools/export` — body `{"url","format":"video"|"audio","start_ms","end_ms"}` → file stream.
  The temporary file and directory are removed once streaming ends or the client disconnects.
- Errors: `{"error": "<code>"}` — `invalid_url`/`unsupported_host`/`invalid_range`/`range_too_long` → 400,
  `media_unavailable` → 502, `tool_missing` → 503, `timeout` → 504 (503 `timeout` when all export slots are busy).
  A malformed body or missing/invalid `url`/`format` → `invalid_url`; missing/invalid `start_ms`/`end_ms` → `invalid_range`.

## Deployment requirements

- Install `yt-dlp` and `ffmpeg` (with libmp3lame and libx264) on the server.
- Environment variables (all optional):
  - `MEDIA_TOOLS_YTDLP_BIN` (default `yt-dlp`)
  - `MEDIA_TOOLS_FFMPEG_BIN` (default `ffmpeg`)
  - `MEDIA_TOOLS_TIMEOUT_SECS` (default `120`)
  - `MEDIA_TOOLS_MAX_CONCURRENT` (default `2`)
- CORS: the gateway only allows origins registered in the DB. Register
  `https://tools.nvnhan0810.com` in the CORS list when deploying; this module does not change CORS logic.
- No database is used; files live only in the OS temp directory during a request.
- Use only for content you are permitted to download and process.
