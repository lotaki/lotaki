'use client';

import {
  Component,
  lazy,
  Suspense,
  useContext,
  useState,
  type ComponentType,
  type ReactNode,
} from 'react';
import type { Placed } from './assemble';
import { StudioContext } from './context';
import { Sign } from './icon';
import { Refused, type Panel, type Points } from './index';
import { Shimmer } from './shimmer';

// React's own type for what lazy() takes
type Load = Parameters<typeof lazy>[0];
/** One component for each load function, so React sees the same one every time. */
const loaded = new WeakMap<Load, ReturnType<typeof lazy>>();
const componentFor = (load: Load) => {
  if (!loaded.has(load)) loaded.set(load, lazy(load));
  return loaded.get(load)!;
};

type CatchProps = {
  /** Another place is another try. */
  at: string;
  broken: (retry: () => void, error: unknown) => ReactNode;
  onRetry: () => void;
  onCrash?: () => void;
  children: ReactNode;
};
class Catch extends Component<CatchProps, { failed: boolean; error?: unknown }> {
  state = { failed: false, error: undefined };
  static getDerivedStateFromError = (error: unknown) => ({ failed: true, error });
  retry = () => {
    this.props.onRetry();
    this.setState({ failed: false });
  };
  componentDidCatch() {
    this.props.onCrash?.();
  }
  componentDidUpdate(before: CatchProps) {
    if (this.state.failed && before.at !== this.props.at) this.retry();
  }
  render() {
    return this.state.failed ? this.props.broken(this.retry, this.state.error) : this.props.children;
  }
}

/**
 * Draws something from a plugin. If it crashes or its file doesn't load, only this part stops. `broken`
 * is for places too small for the usual words, such as a cell, and `waiting` for what stands there until
 * its file has loaded.
 */
export function Shown<Props extends object>({
  item,
  props,
  broken,
  waiting = broken ?? <Shimmer />,
  onCrash,
}: {
  item: Placed<Panel<Props>>;
  props: Props;
  broken?: ReactNode;
  waiting?: ReactNode;
  onCrash?: () => void;
}) {
  const { tenant, branch, rest } = useContext(StudioContext);
  const [tries, setTries] = useState(0);
  const Screen = componentFor(item.load as Load) as ComponentType<object>;
  const { id, name, needs = [] } = item.from;
  // Tables is the page of Tables, and saying so twice helps nobody
  const part = item.title === name ? 'The' : `It's part of ${name}, and the`;
  return (
    // a plugin's styles go inside [data-plugin='its-id'], so they stay in here. The ones it shares go
    // inside [data-share~='its-id'], and reach the plugins that need it too
    <div className="from" data-plugin={id} data-share={[id, ...needs].join(' ')}>
      <Catch
        key={`${id} ${item.id}`}
        at={JSON.stringify([tenant, branch, ...rest])}
        onCrash={onCrash}
        onRetry={() => {
          // a file that didn't load is remembered as failed, so it has to be asked for anew
          loaded.delete(item.load as Load);
          setTries(tries + 1);
        }}
        broken={(retry, error) =>
          broken ?? (
            <div className="emp crash" role="alert">
              <Sign of="warn" mood="error" />
              <p>
                {error instanceof Refused
                  ? error.message
                  : `${item.title} stopped working. ${part} rest of Studio carries on.`}
              </p>
              <button className="btn" type="button" onClick={retry}>
                Try again
              </button>
            </div>
          )
        }
      >
        <Suspense fallback={waiting}>
          <Screen {...props} />
        </Suspense>
      </Catch>
    </div>
  );
}

type PropsOf<T> = T extends Panel<infer Props> ? Props : never;

/** Everything plugins have added to a point, each in a box with its title. */
export function Slot<P extends keyof Points>({
  point,
  props,
}: {
  point: P;
  props: PropsOf<Points[P]>;
}) {
  const items = useContext(StudioContext).items(point) as unknown as Placed<Panel<object>>[];
  return items.map((item) => (
    <section className="win" key={item.id} aria-label={item.title}>
      <h2 className="wh">{item.title}</h2>
      <Shown item={item} props={props as object} />
    </section>
  ));
}
