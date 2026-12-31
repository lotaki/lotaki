/** What a plugin's screens are written with. The types and definePlugin are in '@lotaki/studio'. */
import { useContext } from 'react';
import { StudioContext, type StudioState } from './context';

/** The part of Studio's state that's meant for plugins. */
export const useStudio = (): Pick<
  StudioState,
  'brand' | 'tenant' | 'branch' | 'app' | 'page' | 'may' | 'items' | 'plugins' | 'turn' | 'say'
> & { about: string } => {
  const { brand, tenant, branch, app, page, may, items, plugins, turn, say, connection } =
    useContext(StudioContext);
  return { brand, tenant, branch, app, page, may, items, plugins, turn, say, about: connection.about };
};

/**
 * Gives the page the whole window: the menu, the bar and the heading go. It ends when you go to another
 * page, and when this one can't be shown.
 */
export const useWhole = (): [whole: boolean, setWhole: (on: boolean) => void] => {
  const { whole, setWhole } = useContext(StudioContext);
  return [whole, setWhole];
};

/** Whether this edition has a page, for a button that only makes sense with it. */
export const useHasPage = (id: string) =>
  useContext(StudioContext)
    .items('page')
    .some((p) => p.id === id);

export { Go, useGoTo, useRest } from './route';
export { Answer, useAct, useAsk, useOnce, useService, wordsFor, type Asked } from './data';
export { Shown, Slot } from './shown';
export { forget, isFixed, keep, kept, keptNames, recall } from './kept';
export { isPlaying, subscribeMotion, toggleMotion, useEvery, useMotion } from './motion';

export { Icon, MOODS, Sign, type IconName, type Mood, type Moves, type Moving } from './icon';
export { ICONS, type Meaning } from './signs';
export { cleaned, flip, names, num, plural } from './words';
export {
  Code,
  Confirm,
  Facts,
  Foot,
  IconButton,
  IconChoice,
  IconGo,
  Live,
  Marked,
  Moments,
  Picks,
  Pop,
  Rows,
  Segmented,
  Slider,
  Step,
  Steps,
  Table,
  Title,
  Toggle,
  Views,
  type PickItem,
  type Tone,
} from './pieces';
export {
  Badge,
  Beside,
  Deck,
  DeckLink,
  DeckList,
  Detail,
  Field,
  Find,
  Heading,
  Note,
  Nothing,
  Part,
  Split,
  TextField,
  useFind,
  useRoom,
} from './deck';
export { Divider, useKeptSize } from './divider';
export { Editor, Pane, useTabs, type EditorKey, type EditorTab } from './editor';
export { Scroll, useInView } from './scroll';
export { useSize } from './size';
export { useTheme } from './theme';
export { coloured, type Language } from './code';
export { Coloured } from './coloured';
export { Menu, useOutside, type MenuItem, type MenuPart } from './menu';
export { Select, type Option, type Options } from './select';
