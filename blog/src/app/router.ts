import { createRouter, createWebHistory } from "vue-router";
import { session } from "./services";

export const RouteName = {
  Home: "home",
  Post: "post",
  Shared: "shared",
  Login: "login",
  Callback: "callback",
  Admin: "admin",
  AdminNew: "admin-new",
  AdminEdit: "admin-edit",
} as const;
const CALLBACK_PATH = "/auth/callback";

export const authError = { message: "" };
let ready: Promise<void> | undefined;

export const vueRouter = createRouter({
  history: createWebHistory(),
  routes: [
    {
      path: "/",
      name: RouteName.Home,
      component: () => import("../presentation/pages/Home.vue"),
    },
    {
      path: "/posts/:id",
      name: RouteName.Post,
      component: () => import("../presentation/pages/PostDetail.vue"),
    },
    {
      path: "/shared/:token",
      name: RouteName.Shared,
      component: () => import("../presentation/pages/PostDetail.vue"),
    },
    {
      path: "/login",
      name: RouteName.Login,
      component: () => import("../presentation/pages/Login.vue"),
    },
    {
      path: CALLBACK_PATH,
      name: RouteName.Callback,
      component: () => import("../presentation/pages/Login.vue"),
    },
    {
      path: "/admin",
      name: RouteName.Admin,
      meta: { requiresAuth: true },
      component: () => import("../presentation/pages/AdminList.vue"),
    },
    {
      path: "/admin/posts/new",
      name: RouteName.AdminNew,
      meta: { requiresAuth: true },
      component: () => import("../presentation/pages/PostForm.vue"),
    },
    {
      path: "/admin/posts/:id/edit",
      name: RouteName.AdminEdit,
      meta: { requiresAuth: true },
      component: () => import("../presentation/pages/PostForm.vue"),
    },
    { path: "/:pathMatch(.*)*", redirect: "/" },
  ],
  scrollBehavior: () => ({ top: 0 }),
});

vueRouter.beforeEach(async (to) => {
  ready ??= (async () => {
    try {
      const url = new URL(window.location.href);
      if (url.pathname === CALLBACK_PATH) await session.completeLogin(url);
      else await session.restore();
    } catch (e) {
      authError.message = e instanceof Error ? e.message : "Unable to sign in.";
    }
  })();
  await ready;
  if (to.meta.requiresAuth && !session.state.user) return "/login";
  if (session.state.user && to.name === RouteName.Login) return "/admin";
  if (session.state.user && to.name === RouteName.Callback) return "/admin";
});
