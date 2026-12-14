import { ref, type Ref } from "vue";
import { ErrorCode, HttpStatus } from "../domain/constants";
import { session } from "../app/services";
import { vueRouter } from "../app/router";
import { ApiError, errorMessage } from "../infrastructure/transport";

export interface AdminErrorState {
  forbidden: Ref<boolean>;
  message: Ref<string>;
  /** Returns true when the error was a field-validation error left to the caller. */
  handle: (error: unknown) => Promise<void>;
  logout: () => Promise<void>;
}

export async function logoutAndLogin(): Promise<void> {
  try {
    await session.logout();
  } catch {
    // The local session is already cleared; the revoke call is best effort.
  }
  await vueRouter.replace("/login");
}

export function useAdminErrors(): AdminErrorState {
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
        await logoutAndLogin();
        return;
      }
    }
    message.value = errorMessage(error);
  }
  return { forbidden, message, handle, logout: logoutAndLogin };
}
