import { Component, type ErrorInfo, type ReactNode } from "react";

interface Props {
  children: ReactNode;
}

interface State {
  errorMessage: string | null;
}

export class ErrorBoundary extends Component<Props, State> {
  override state: State = { errorMessage: null };

  static getDerivedStateFromError(error: Error): State {
    return { errorMessage: error?.message || "界面渲染出现意外异常" };
  }

  override componentDidCatch(error: Error, info: ErrorInfo): void {
    console.error("[claude-shield] Unhandled UI render error:", error, info.componentStack);
  }

  override render(): ReactNode {
    if (!this.state.errorMessage) {
      return this.props.children;
    }
    return (
      <div
        role="alert"
        className="flex min-h-screen w-full items-center justify-center p-6"
        style={{ background: "var(--canvas-bg)", color: "var(--ink-primary)" }}
      >
        <div
          className="w-full max-w-[420px] space-y-3 rounded-[18px] border p-5"
          style={{
            background: "var(--card-surface)",
            borderColor: "var(--card-border)",
            boxShadow: "var(--modal-shadow)",
          }}
        >
          <div className="text-[15px] font-semibold">界面出现异常，底层防护仍在运行</div>
          <p className="text-[12.5px] leading-relaxed" style={{ color: "var(--label-color)" }}>
            {this.state.errorMessage}
          </p>
          <button
            type="button"
            onClick={() => {
              this.setState({ errorMessage: null });
              if (typeof window !== "undefined") window.location.reload();
            }}
            className="inline-flex h-[34px] cursor-pointer items-center justify-center rounded-[10px] border px-4 text-[12.5px] font-semibold"
            style={{
              background: "var(--recessed-tray)",
              borderColor: "var(--card-border)",
              color: "var(--ink-primary)",
            }}
          >
            重新加载界面
          </button>
        </div>
      </div>
    );
  }
}
