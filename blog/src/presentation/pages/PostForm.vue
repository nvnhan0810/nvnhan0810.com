<script setup lang="ts">
import { computed, onMounted, reactive, ref } from "vue";
import { useRoute, useRouter } from "vue-router";
import { Save, ArrowLeft } from "lucide-vue-next";
import { adminBlog } from "../../app/services";
import { savePost, ValidationFailure } from "../../application/use-cases";
import { FieldError, PostStatus, Visibility } from "../../domain/constants";
import { emptyPostInput, normalizeTags } from "../../domain/post";
import { ApiError } from "../../infrastructure/transport";
import { useAdminErrors } from "../admin-errors";
import AccessDenied from "../components/AccessDenied.vue";

const FIELD_MESSAGES: Record<string, string> = {
  [FieldError.Required]: "This field is required",
  [FieldError.TooLong]: "This is too long",
  [FieldError.Invalid]: "This value is invalid",
  [FieldError.TooMany]: "Too many items",
  [FieldError.OutOfRange]: "Value is out of range",
};

const route = useRoute();
const router = useRouter();
const id = computed(() =>
  typeof route.params.id === "string" ? route.params.id : null,
);
const form = reactive(emptyPostInput());
const tagsText = ref("");
const fieldErrors = ref<Record<string, string>>({});
const saving = ref(false);
const loading = ref(false);
const { forbidden, message, handle, logout } = useAdminErrors();

const tags = computed(() => normalizeTags(tagsText.value));
const isPublic = computed(() => form.visibility === Visibility.Public);

function errorText(field: string): string {
  const code = fieldErrors.value[field];
  return code ? (FIELD_MESSAGES[code] ?? code) : "";
}

onMounted(async () => {
  if (!id.value) return;
  loading.value = true;
  try {
    const post = await adminBlog.get(id.value);
    form.title = post.title;
    form.short_description = post.short_description;
    form.body = post.body;
    form.visibility = post.visibility;
    form.status = post.status ?? PostStatus.Draft;
    tagsText.value = post.tags.join(", ");
  } catch (e) {
    await handle(e);
  } finally {
    loading.value = false;
  }
});

async function submit(): Promise<void> {
  fieldErrors.value = {};
  message.value = "";
  saving.value = true;
  try {
    await savePost(adminBlog, id.value, { ...form, tags: tags.value });
    await router.push("/admin");
  } catch (e) {
    if (e instanceof ValidationFailure)
      fieldErrors.value = { ...e.fields } as Record<string, string>;
    else if (e instanceof ApiError && Object.keys(e.fields).length > 0)
      fieldErrors.value = e.fields;
    else await handle(e);
  } finally {
    saving.value = false;
  }
}
</script>
<template>
  <section class="detail">
    <RouterLink to="/admin" class="back"
      ><ArrowLeft :size="16" />Back to posts</RouterLink
    >
    <AccessDenied v-if="forbidden" @logout="logout" />
    <p v-else-if="loading" class="muted" role="status">Loading…</p>
    <form v-else class="card form" novalidate @submit.prevent="submit">
      <h1>{{ id ? "Edit post" : "New post" }}</h1>
      <div class="field">
        <label for="title">Title</label>
        <input id="title" v-model="form.title" type="text" />
        <span v-if="errorText('title')" class="error">{{
          errorText("title")
        }}</span>
      </div>
      <div class="field">
        <label for="short_description">Short description</label>
        <textarea
          id="short_description"
          v-model="form.short_description"
          rows="2"
        />
        <span v-if="errorText('short_description')" class="error">{{
          errorText("short_description")
        }}</span>
      </div>
      <div class="field">
        <label for="body">Body</label>
        <textarea id="body" v-model="form.body" rows="12" />
        <span v-if="errorText('body')" class="error">{{
          errorText("body")
        }}</span>
      </div>
      <div class="field">
        <label for="tags">Tags</label>
        <input
          id="tags"
          placeholder="Comma-separated tags"
          v-model="tagsText"
        />
        <span class="chips"
          ><span v-for="tag in tags" :key="tag" class="chip"
            >#{{ tag }}</span
          ></span
        >
        <span v-if="errorText('tags')" class="error">{{
          errorText("tags")
        }}</span>
      </div>
      <fieldset>
        <legend>Visibility</legend>
        <label class="inline"
          ><input
            v-model="form.visibility"
            type="radio"
            :value="Visibility.Public"
          />Public</label
        >
        <label class="inline"
          ><input
            v-model="form.visibility"
            type="radio"
            :value="Visibility.Private"
          />Private</label
        >
        <span v-if="errorText('visibility')" class="error">{{
          errorText("visibility")
        }}</span>
      </fieldset>
      <label v-if="isPublic"
        >Status
        <select v-model="form.status">
          <option :value="PostStatus.Draft">Draft</option>
          <option :value="PostStatus.Published">Published</option>
        </select>
        <span v-if="errorText('status')" class="error">{{
          errorText("status")
        }}</span></label
      >
      <p v-if="message" class="error" role="alert">{{ message }}</p>
      <button class="primary" type="submit" :disabled="saving">
        <Save :size="16" />{{ saving ? "Saving…" : "Save" }}
      </button>
    </form>
  </section>
</template>
