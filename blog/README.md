# Blog

Standalone Vue 3 frontend for the blog: a public note-style card grid, private posts shared through time-limited links, and an admin area for the blog owner.

## Environment variables

Copy `.env.example` to `.env` to override the defaults.

| Variable             | Default                 | Purpose                                                                                                              |
| -------------------- | ----------------------- | -------------------------------------------------------------------------------------------------------------------- |
| `VITE_API_BASE_URL`  | `http://localhost:8088` | API origin. The blog API is `${VITE_API_BASE_URL}/blog/v1`; login goes to `${VITE_API_BASE_URL}/auth/sso/authorize`. |
| `VITE_SSO_CLIENT_ID` | `blog-web`              | SSO client id used for the OAuth PKCE flow.                                                                          |

The dev server runs on port **5178** (`strictPort`). Register the OAuth callback `http://localhost:5178/auth/callback` for the `blog-web` SSO client.

## Scripts

- `npm run dev` – start the dev server on port 5178
- `npm run build` – type-check and build for production
- `npm run preview` – preview the production build (port 4178)
- `npm run type-check` – `vue-tsc --noEmit`
- `npm run lint` – ESLint
- `npm run format` / `npm run format:check` – Prettier
- `npm run test` – Vitest
- `npm run check` – type-check, lint, format check, tests and build

## Routes

- `/` public posts, filter with `?tag=`
- `/posts/:id` public post
- `/shared/:token` private post via share link
- `/admin`, `/admin/posts/new`, `/admin/posts/:id/edit` admin (login required)
- `/auth/callback` OAuth callback

## Architecture

`src/domain` (models, validation, constants) → `src/application` (ports, use cases, OAuth/session) → `src/infrastructure` (fetch client) → `src/presentation` (pages, components); `src/app` is the composition root.
