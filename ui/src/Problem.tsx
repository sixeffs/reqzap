import {
  Braces,
  ChevronRight,
  CircleAlert,
  Hourglass,
  SearchX,
  ShieldAlert,
  Unplug,
  type LucideIcon,
} from "lucide-react";
import type { ReactNode } from "react";
import { describe, type Problem } from "./problems";

const icons: Record<Problem["kind"], LucideIcon> = {
  variable: Braces,
  lookup: SearchX,
  refused: Unplug,
  slow: Hourglass,
  certificate: ShieldAlert,
  encryption: ShieldAlert,
  cut: Unplug,
  other: CircleAlert,
};

type Props = {
  error: string;
  /** The address that was typed, to name the server when the error doesn't. */
  address?: string;
  /** What to offer when a variable has no value. */
  onVariable?: (name: string) => ReactNode;
};

/** An error with what it means and what to do about it. The technical text stays one click away. */
export function ProblemCard({ error, address, onVariable }: Props) {
  const problem = describe(error, address);
  const Icon = icons[problem.kind];
  return (
    <div className="error" role="alert" data-kind={problem.kind}>
      <span className="symbol" aria-hidden="true">
        <Icon />
      </span>
      <div>
        <h3>{problem.title}</h3>
        <p>{problem.help}</p>
        {problem.variable !== undefined && onVariable?.(problem.variable)}
        {problem.details && (
          <details>
            <summary>
              <ChevronRight />
              Technical details
            </summary>
            <code>{problem.details}</code>
          </details>
        )}
      </div>
    </div>
  );
}
