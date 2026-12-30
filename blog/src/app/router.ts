import PostForm from "../presentation/pages/PostForm.vue";
import { createRouter, type Router, type RouterHistory } from "vue-router";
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
const UNABLE_TO_SIGN_IN = "Unable to sign in.";

export function createBlogRouter(history: RouterHistory): Router {
  // Auth-restore state is scoped to this router instance.
  let ready: Promise<void> | undefined;
  authError.message = "";

  const router = createRouter({
    history,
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
        component: PostForm,
      },
      {
        path: "/admin/posts/:id/edit",
        name: RouteName.AdminEdit,
        meta: { requiresAuth: true },
        component: PostForm,
      },
      { path: "/:pathMatch(.*)*", redirect: "/" },
    ],
    scrollBehavior: () => ({ top: 0 }),
  });
  router.beforeEach(async (to) => {
    ready ??= (async () => {
      try {
        const url = new URL(to.fullPath, window.location.origin);
        if (url.pathname === CALLBACK_PATH) await session.completeLogin(url);
        else await session.restore();
      } catch (e) {
        authError.message = e instanceof Error ? e.message : UNABLE_TO_SIGN_IN;
      }
    })();
    await ready;
    if (to.meta.requiresAuth && !session.state.user) {
      if (!authError.message && !session.state.busy) {
        try {
          await session.login();
        } catch (e) {
          authError.message =
            e instanceof Error ? e.message : UNABLE_TO_SIGN_IN;
        }
      }
      return "/login";
    }
    if (session.state.user && to.name === RouteName.Login) return "/admin";
    if (session.state.user && to.name === RouteName.Callback) return "/admin";
  });
  return router;
}
