import { createApp } from "vue";
import { createWebHistory } from "vue-router";
import App from "./app/App.vue";
import { SESSION_THEME_KEY } from "./app/config";
import { createBlogRouter } from "./app/router";
import "./presentation/styles.css";

const theme = localStorage.getItem(SESSION_THEME_KEY) || "system";
document.documentElement.dataset.theme =
  theme === "system"
    ? matchMedia("(prefers-color-scheme: dark)").matches
      ? "dark"
      : "light"
    : theme;
createApp(App).use(createBlogRouter(createWebHistory())).mount("#app");
