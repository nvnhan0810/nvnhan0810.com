import { ref, type Ref } from "vue";
import { useRouter, type Router } from "vue-router";
import { ErrorCode, HttpStatus } from "../domain/constants";
import { session } from "../app/services";
import { ApiError, errorMessage } from "../infrastructure/transport";

export interface AdminErrorState {
  forbidden: Ref<boolean>;
  message: Ref<string>;
  /** Maps an API error to view state; 401 signs out and redirects to login. */
  handle: (error: unknown) => Promise<void>;
  logout: () => Promise<void>;
}

export async function logoutAndLogin(router: Router): Promise<void> {
  try {
    await session.logout();
  } catch {
    // The local session is already cleared; the revoke call is best effort.
  }
  await router.replace("/login");
}

export function useAdminErrors(): AdminErrorState {
  const router = useRouter();
  const forbidden = ref(false);
  const message = ref("");
  async function handle(error: unknown): Promise<void> {
    if (error instanceof ApiError) {
      if (
        error.status === HttpStatus.Forbidden &&
        error.code === ErrorCode.Forbidden
      ) {
        forbidden.value = true;
        return;
      }
      // Token refresh was already attempted once by the API client.
      if (
        error.status === HttpStatus.Unauthorized ||
        error.code === ErrorCode.InvalidGrant
      ) {
        try {
          await session.login();
        } catch (e) {
          message.value = errorMessage(e);
        }
        return;
      }
    }
    message.value = errorMessage(error);
  }
  return { forbidden, message, handle, logout: () => logoutAndLogin(router) };
}
