<script setup lang="ts">
import { ref, watch, computed } from "vue";
import { useRoute, useRouter } from "vue-router";
import { X } from "lucide-vue-next";
import { publicBlog } from "../../app/services";
import type { PostSummary } from "../../domain/models";
import { errorMessage } from "../../infrastructure/transport";
import PostCard from "../components/PostCard.vue";

const route = useRoute();
const router = useRouter();
const posts = ref<PostSummary[]>([]);
const loading = ref(true);
const error = ref("");
const tag = computed(() =>
  typeof route.query.tag === "string" ? route.query.tag : "",
);
let requestId = 0;
async function load(): Promise<void> {
  const current = ++requestId;
  loading.value = true;
  error.value = "";
  try {
    const items = await publicBlog.listPosts(tag.value || undefined);
    if (current === requestId) posts.value = items;
  } catch (e) {
    if (current === requestId) error.value = errorMessage(e);
  } finally {
    if (current === requestId) loading.value = false;
  }
}
watch(tag, load, { immediate: true });
function filter(next: string): void {
  void router.push({ path: "/", query: { tag: next } });
}
function clear(): void {
  void router.push({ path: "/" });
}
</script>
<template>
  <section>
    <div v-if="tag" class="filter">
      Tag: <span class="chip active">#{{ tag }}</span>
      <button class="icon-button" aria-label="Clear filter" @click="clear">
        <X :size="16" />
      </button>
    </div>
    <p v-if="error" class="error" role="alert">{{ error }}</p>
    <p v-else-if="loading" class="muted" role="status">Loading…</p>
    <p v-else-if="posts.length === 0" class="empty">No posts yet</p>
    <div v-else class="grid">
      <PostCard
        v-for="post in posts"
        :key="post.id"
        :post="post"
        @tag="filter"
      />
    </div>
  </section>
</template>
