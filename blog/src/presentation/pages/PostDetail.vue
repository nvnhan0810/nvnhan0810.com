<script setup lang="ts">
import { ref, watch } from "vue";
import { useRoute } from "vue-router";
import { Lock, ArrowLeft } from "lucide-vue-next";
import { publicBlog } from "../../app/services";
import { ErrorCode, HttpStatus } from "../../domain/constants";
import type { PublicPost } from "../../domain/models";
import { ApiError, errorMessage } from "../../infrastructure/transport";
import { formatDate } from "../format";

const route = useRoute();
const post = ref<PublicPost | null>(null);
const loading = ref(true);
const error = ref("");
const isShared = ref(false);
let requestId = 0;

function describe(e: unknown, shared: boolean): string {
  if (e instanceof ApiError) {
    if (shared && e.status === HttpStatus.Gone)
      return "This share link has expired";
    if (e.status === HttpStatus.NotFound || e.code === ErrorCode.NotFound)
      return shared ? "Share link not found" : "Post not found";
  }
  return errorMessage(e);
}

async function load(): Promise<void> {
  const current = ++requestId;
  const token =
    typeof route.params.token === "string" ? route.params.token : "";
  const id = typeof route.params.id === "string" ? route.params.id : "";
  isShared.value = token !== "";
  loading.value = true;
  error.value = "";
  post.value = null;
  try {
    const result = token
      ? await publicBlog.getShared(token)
      : await publicBlog.getPost(id);
    if (current === requestId) post.value = result;
  } catch (e) {
    if (current === requestId) error.value = describe(e, token !== "");
  } finally {
    if (current === requestId) loading.value = false;
  }
}
watch(() => route.fullPath, load, { immediate: true });
</script>
<template>
  <section class="detail">
    <RouterLink v-if="!isShared" to="/" class="back"
      ><ArrowLeft :size="16" />All posts</RouterLink
    >
    <p v-if="loading" class="muted" role="status">Loading…</p>
    <p v-else-if="error" class="card state-card" role="alert">{{ error }}</p>
    <article v-else-if="post" class="card detail-card">
      <span v-if="isShared" class="badge badge-private"
        ><Lock :size="12" />Private · shared link</span
      >
      <h1>{{ post.title }}</h1>
      <p v-if="post.short_description" class="desc">
        {{ post.short_description }}
      </p>
      <div class="chips">
        <span v-for="tag in post.tags" :key="tag" class="chip">#{{ tag }}</span>
      </div>
      <time class="muted" :datetime="post.created_at">{{
        formatDate(post.created_at)
      }}</time>
      <div class="body">{{ post.body }}</div>
    </article>
  </section>
</template>
