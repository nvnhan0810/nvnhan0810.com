<script setup lang="ts">
import { NotebookPen, Sun, LayoutGrid } from "lucide-vue-next";
import { SESSION_THEME_KEY } from "./config";
import { session } from "./services";

const THEME_DARK = "dark";
const THEME_LIGHT = "light";
function toggleTheme(): void {
  const theme =
    document.documentElement.dataset.theme === THEME_DARK
      ? THEME_LIGHT
      : THEME_DARK;
  document.documentElement.dataset.theme = theme;
  localStorage.setItem(SESSION_THEME_KEY, theme);
}
</script>
<template>
  <header class="app-header">
    <RouterLink class="brand" to="/"><NotebookPen :size="20" />Blog</RouterLink>
    <nav aria-label="Main">
      <RouterLink v-if="session.state.user" to="/admin"
        ><LayoutGrid :size="16" />Admin</RouterLink
      >
      <button
        class="icon-button"
        aria-label="Toggle theme"
        @click="toggleTheme"
      >
        <Sun :size="18" />
      </button>
    </nav>
  </header>
  <main class="app-main"><RouterView /></main>
</template>
