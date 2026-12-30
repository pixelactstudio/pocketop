// A list with the details of one of its entries: beside it from 1200 px, a page of its own below
// that, at the same address. Escape closes, and the focus goes in and comes back.
import { clean } from '@pocketop/client/check.ts';
import { type LinkProps, Outlet, useChildMatches, useLocation, useNavigate, useRouter } from '@tanstack/react-router';
import { createContext, type ReactNode, Suspense, useContext, useEffect, useRef, useSyncExternalStore } from 'react';

import { useScreen } from '../context.ts';
import { Icon } from '../parts.tsx';
import { useTitle } from '../use.ts';
import type { Head } from './page.tsx';

declare module '@tanstack/react-router' {
  interface HistoryState {
    /** The list is one step back. */
    fromList?: boolean;
  }
}

const CloseContext = createContext<() => void>(() => {});

const wide = () => matchMedia('(min-width: 1200px)');
const watchWide = (changed: () => void) => {
  const media = wide();
  media.addEventListener('change', changed);
  return () => media.removeEventListener('change', changed);
};
/** Whether details stand beside their list. */
export const useIsWide = (): boolean => useSyncExternalStore(watchWide, () => wide().matches);

/**
 * The props of a link in a list that opens a detail: `<Link {...open} to=…>`. A detail after
 * another one takes its place in the history of the browser.
 */
export function useOpenDetail() {
  const isOpen = useChildMatches({ select: (matches) => matches.some((match) => match.staticData.detail) });
  const fromList = useLocation({ select: (location) => location.state.fromList ?? false });
  return { replace: isOpen, resetScroll: false, state: { fromList: isOpen ? fromList : true } };
}

export function ListDetail({
  back,
  first,
  children,
}: {
  /** The address of the list, for a detail that was opened by its own address. */
  back: LinkProps;
  /** What stands beside the list while nothing is chosen, where there is room for both. */
  first?: ReactNode;
  /** The list. */
  children: ReactNode;
}) {
  const isOpen = useChildMatches({ select: (matches) => matches.some((match) => match.staticData.detail) });
  const isWide = useIsWide();
  const beside = !isOpen && isWide ? first : null;
  const href = useLocation({ select: (location) => location.pathname + location.searchStr });
  const router = useRouter();
  const navigate = useNavigate();
  const list = useRef<HTMLDivElement>(null);
  const panel = useRef<HTMLElement>(null);
  /** The link of the list that was last followed. The focus goes back to it. */
  const opened = useRef<string | null>(null);

  const close = () => {
    if (router.history.location.state.fromList) router.history.back();
    else void navigate({ ...back, replace: true } as Parameters<typeof navigate>[0]);
  };

  const wasOpen = useRef(false);

  useEffect(() => {
    if (isOpen) {
      wasOpen.current = true;
      // Where the detail takes the place of the list, it begins at the top.
      if (!wide().matches) scrollTo(0, 0);
      panel.current?.focus({ preventScroll: true });
    } else if (wasOpen.current) {
      wasOpen.current = false;
      if (opened.current) list.current?.querySelector<HTMLElement>(`a[href="${CSS.escape(opened.current)}"]`)?.focus({ preventScroll: true });
    }
  }, [isOpen, href]);

  useEffect(() => {
    if (!isOpen) return;
    const key = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented) return;
      // Escape belongs to a field, a question or a menu first.
      if ((event.target as Element).closest('input, select, textarea') || document.querySelector('dialog[open], :popover-open')) return;
      close();
    };
    addEventListener('keydown', key);
    return () => removeEventListener('keydown', key);
  });

  return (
    <div className={isOpen || beside ? 'sheet split open' : 'sheet split'}>
      <div
        className="split-list"
        ref={list}
        onClickCapture={(event) => {
          const link = (event.target as Element).closest('a');
          if (link) opened.current = link.getAttribute('href');
        }}
      >
        {children}
      </div>
      {isOpen || beside ? (
        <aside className="split-detail" aria-label="Details" tabIndex={-1} ref={panel}>
          <CloseContext value={close}>
            <Suspense fallback={null}>{isOpen ? <Outlet /> : beside}</Suspense>
          </CloseContext>
        </aside>
      ) : null}
    </div>
  );
}

/** The head of the detail that stands beside a list. */
export function DetailHead({ title, second, actions, mark }: Head & { mark?: ReactNode }) {
  const close = useContext(CloseContext);
  const { machine } = useScreen();
  useTitle(`${title} · ${clean(machine.name)}`);
  return (
    <header className="detail-head">
      <button className="icon-button detail-back" aria-label="Back to the list" onClick={close}>
        <Icon name="back" />
      </button>
      {mark}
      <div className="words">
        <h2>{title}</h2>
        {second ? <p className="quiet">{second}</p> : null}
      </div>
      {actions ? <div className="actions">{actions}</div> : null}
      {/* Always the last on the right, so that it stands at one place on every detail. */}
      <button className="icon-button detail-close" aria-label="Close the details" onClick={close}>
        <Icon name="close" />
      </button>
    </header>
  );
}
