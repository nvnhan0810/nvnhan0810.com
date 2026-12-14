<script setup lang="ts">
import type { PostSummary } from "../../domain/models";
import { formatDate } from "../format";
defineProps<{ post: PostSummary }>();
defineEmits<{ tag: [tag: string] }>();
</script>
<template>
  <article class="card">
    <h2>
      <RouterLink :to="`/posts/${post.id}`">{{ post.title }}</RouterLink>
    </h2>
    <p v-if="post.short_description" class="desc">
      {{ post.short_description }}
    </p>
    <div class="chips">
      <button
        v-for="tag in post.tags"
        :key="tag"
        class="chip"
        type="button"
        @click="$emit('tag', tag)"
      >
        #{{ tag }}
      </button>
    </div>
    <time class="muted" :datetime="post.created_at">{{
      formatDate(post.created_at)
    }}</time>
  </article>
</template>
