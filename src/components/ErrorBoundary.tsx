// Keeps one broken view from blanking the whole launcher: shows the error and a way back instead.
import { Component, type ReactNode } from "react";
import { t } from "../i18n";

export class ErrorBoundary extends Component<{ children: ReactNode; resetKey: string }, { error: string | null }> {
  state = { error: null as string | null };
  static getDerivedStateFromError(e: unknown) { return { error: e instanceof Error ? e.message : String(e) }; }
  componentDidUpdate(prev: { resetKey: string }) {
    if (prev.resetKey !== this.props.resetKey && this.state.error) this.setState({ error: null });
  }
  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div className="empty-ng bevel" role="alert" style={{ marginTop: 20 }}>
        <b>{t("ng.view_error")}</b>
        <code style={{ display: "block", margin: "8px 0 14px", color: "var(--muted)", fontSize: 12.5 }}>{this.state.error}</code>
        <button className="btn" onClick={() => this.setState({ error: null })}>{t("common.retry")}</button>
      </div>
    );
  }
}
