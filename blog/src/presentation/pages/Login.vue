<script setup lang="ts">
import { ref } from "vue";
import { session } from "../../app/services";
import { authError } from "../../app/router";

const error = ref(authError.message);
async function login(): Promise<void> {
  error.value = "";
  try {
    await session.login();
  } catch (e) {
    error.value = e instanceof Error ? e.message : "Unable to sign in.";
  }
}
</script>
<template>
  <section class="card state-card">
    <h1>Blog admin</h1>
    <p class="muted">Sign in to manage your posts.</p>
    <button class="primary" :disabled="session.state.busy" @click="login">
      Sign in with Identity
    </button>
    <p v-if="error" class="error" role="alert">{{ error }}</p>
  </section>
</template>
