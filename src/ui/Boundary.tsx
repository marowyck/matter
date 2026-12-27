import { Component, type ReactNode } from "react";

/** Keeps a failure in one area from blanking the whole window. */
export class Boundary extends Component<{ children: ReactNode }, { error?: Error }> {
  state: { error?: Error } = {};
  static getDerivedStateFromError(error: Error) {
    return { error };
  }
  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    return (
      <div className="empty" role="alert">
        <h2>This view stopped working</h2>
        <p>Your index and files are not affected.</p>
        <code>{error.message}</code>
        <button onClick={() => this.setState({ error: undefined })}>Try again</button>
      </div>
    );
  }
}
