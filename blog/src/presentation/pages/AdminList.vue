<script setup lang="ts">
import { onBeforeUnmount, onMounted, reactive, ref } from "vue";
import {
  Plus,
  Pencil,
  Trash2,
  Link as LinkIcon,
  Copy,
  Ban,
  LogOut,
} from "lucide-vue-next";
import { adminBlog } from "../../app/services";
import { createShare } from "../../application/use-cases";
import { ValidationFailure } from "../../application/use-cases";
import { Limits, Visibility } from "../../domain/constants";
import type { AdminPost } from "../../domain/models";
import { BadgeKind, badgeKind, shareLink, shareState } from "../../domain/post";
import { useAdminErrors } from "../admin-errors";
import { formatDate } from "../format";
import AccessDenied from "../components/AccessDenied.vue";

const CLOCK_TICK_MS = 30000;
const COPIED_RESET_MS = 2000;
const CONFIRM_DELETE = "Delete this post? This cannot be undone.";

const posts = ref<AdminPost[]>([]);
const loading = ref(true);
const now = ref(Date.now());
const sharing = ref<string | null>(null);
const ttl = reactive<Record<string, number>>({});
const rowErrors = reactive<Record<string, string>>({});
const copied = ref("");
const { forbidden, message, handle, logout } = useAdminErrors();
let timer: ReturnType<typeof setInterval> | undefined;

function replace(updated: AdminPost): void {
  posts.value = posts.value.map((p) => (p.id === updated.id ? updated : p));
}
async function load(): Promise<void> {
  loading.value = true;
  try {
    posts.value = await adminBlog.list();
    for (const post of posts.value) ttl[post.id] ??= Limits.TtlDefaultMinutes;
  } catch (e) {
    await handle(e);
  } finally {
    loading.value = false;
  }
}
async function remove(post: AdminPost): Promise<void> {
  if (!window.confirm(CONFIRM_DELETE)) return;
  try {
    await adminBlog.remove(post.id);
    posts.value = posts.value.filter((p) => p.id !== post.id);
  } catch (e) {
    await handle(e);
  }
}
async function share(post: AdminPost): Promise<void> {
  rowErrors[post.id] = "";
  try {
    await createShare(
      adminBlog,
      post.id,
      ttl[post.id] ?? Limits.TtlDefaultMinutes,
    );
    sharing.value = null;
    replace(await adminBlog.get(post.id));
    now.value = Date.now();
  } catch (e) {
    if (e instanceof ValidationFailure)
      rowErrors[post.id] =
        `Minutes must be between ${Limits.TtlMinMinutes} and ${Limits.TtlMaxMinutes}`;
    else await handle(e);
  }
}
async function revoke(post: AdminPost): Promise<void> {
  try {
    await adminBlog.revokeShare(post.id);
    replace({ ...post, share: null });
  } catch (e) {
    await handle(e);
  }
}
async function copy(token: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(
      shareLink(window.location.origin, token),
    );
    copied.value = token;
    setTimeout(() => {
      if (copied.value === token) copied.value = "";
    }, COPIED_RESET_MS);
  } catch {
    message.value = "Could not copy the link.";
  }
}
function badgeLabel(post: AdminPost): string[] {
  switch (badgeKind(post)) {
    case BadgeKind.Private:
      return ["Private"];
    case BadgeKind.PublicPublished:
      return ["Public", "Published"];
    default:
      return ["Public", "Draft"];
  }
}
function shareLabel(post: AdminPost): string {
  const state = shareState(post.share, now.value);
  if (state.kind === "active") return `Share expires in ${state.duration}`;
  return state.kind === "expired" ? "Share expired" : "";
}
onMounted(() => {
  timer = setInterval(() => (now.value = Date.now()), CLOCK_TICK_MS);
  void load();
});
onBeforeUnmount(() => clearInterval(timer));
</script>
<template>
  <section>
    <AccessDenied v-if="forbidden" @logout="logout" />
    <template v-else>
      <div class="toolbar">
        <h1>Your posts</h1>
        <div class="actions">
          <RouterLink class="button primary" to="/admin/posts/new"
            ><Plus :size="16" />New post</RouterLink
          >
          <button @click="logout"><LogOut :size="16" />Logout</button>
        </div>
      </div>
      <p v-if="message" class="error" role="alert">{{ message }}</p>
      <p v-if="loading" class="muted" role="status">Loading…</p>
      <p v-else-if="posts.length === 0" class="empty">No posts yet</p>
      <div v-else class="grid">
        <article v-for="post in posts" :key="post.id" class="card">
          <div class="badges">
            <span
              v-for="label in badgeLabel(post)"
              :key="label"
              class="badge"
              :class="{
                'badge-private': label === 'Private',
                'badge-draft': label === 'Draft',
                'badge-published': label === 'Published',
              }"
              >{{ label }}</span
            >
            <span v-if="shareLabel(post)" class="badge badge-share">{{
              shareLabel(post)
            }}</span>
          </div>
          <h2>{{ post.title }}</h2>
          <p v-if="post.short_description" class="desc">
            {{ post.short_description }}
          </p>
          <div class="chips">
            <span v-for="tag in post.tags" :key="tag" class="chip"
              >#{{ tag }}</span
            >
          </div>
          <time class="muted" :datetime="post.updated_at">{{
            formatDate(post.updated_at)
          }}</time>
          <div class="actions">
            <RouterLink class="button" :to="`/admin/posts/${post.id}/edit`"
              ><Pencil :size="14" />Edit</RouterLink
            >
            <button class="danger" @click="remove(post)">
              <Trash2 :size="14" />Delete
            </button>
          </div>
          <div v-if="post.visibility === Visibility.Private" class="share">
            <button v-if="sharing !== post.id" @click="sharing = post.id">
              <LinkIcon :size="14" />{{
                post.share ? "Renew share link" : "Share"
              }}</button
            ><template v-else
              ><label
                >Minutes
                <input
                  v-model.number="ttl[post.id]"
                  type="number"
                  :min="Limits.TtlMinMinutes"
                  :max="Limits.TtlMaxMinutes"
                  :aria-label="`Share TTL in minutes for ${post.title}`"
              /></label>
              <button @click="share(post)">
                <LinkIcon :size="14" />{{
                  post.share ? "Confirm renewal" : "Create link"
                }}
              </button>
              <button @click="sharing = null">Cancel</button></template
            ><template v-if="post.share">
              <button @click="copy(post.share.token)">
                <Copy :size="14" />{{
                  copied === post.share.token ? "Copied" : "Copy link"
                }}
              </button>
              <button @click="revoke(post)"><Ban :size="14" />Revoke</button>
            </template>
            <p v-if="rowErrors[post.id]" class="error">
              {{ rowErrors[post.id] }}
            </p>
          </div>
        </article>
      </div>
    </template>
  </section>
</template>
