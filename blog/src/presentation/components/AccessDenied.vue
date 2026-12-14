<script setup lang="ts">
import { ShieldAlert, LogOut } from "lucide-vue-next";
defineEmits<{ logout: [] }>();
</script>
<template>
  <section class="card state-card" role="alert">
    <ShieldAlert :size="32" />
    <p>This account does not have access to the blog admin</p>
    <button class="primary" @click="$emit('logout')">
      <LogOut :size="16" />Logout
    </button>
  </section>
</template>
