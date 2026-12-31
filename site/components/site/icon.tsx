/** Every icon in public/icons.svg. */
export type IconName =
  | 'table-2'
  | 'history'
  | 'search'
  | 'chart-scatter'
  | 'waypoints'
  | 'radio'
  | 'git-merge'
  | 'undo-2'
  | 'rotate-ccw'
  | 'check'
  | 'pause'
  | 'play'
  | 'zap-off'
  | 'ticket'
  | 'receipt'
  | 'users'
  | 'plus'
  | 'server'
  | 'file-text'
  | 'chart-line'
  | 'map-pin'
  | 'file-pen'
  | 'folder'
  | 'hard-drive'
  | 'repeat'
  | 'git-branch'
  | 'eye'
  | 'flask-conical'
  | 'fingerprint-pattern'
  | 'pencil-line'
  | 'list-checks'
  | 'shield-check'
  | 'bot'
  | 'key-round'
  | 'archive'
  | 'clock'
  | 'menu'
  | 'chevron-right'
  | 'lock'
  | 'triangle-alert'
  | 'user'
  | 'zap'
  | 'database'
  | 'typescript'
  | 'react'
  | 'modelcontextprotocol'
  | 'github'
  | 'rust'
  | 'ollama'
  | 'chevrons-up-down'
  | 'arrow-up'
  | 'arrow-down'
  | 'columns-3'
  | 'x'
  | 'hash'
  | 'type'
  | 'calendar'
  | 'link'
  | 'circle-dot'
  | 'list-filter'
  | 'panel-left'
  | 'copy'
  | 'trash-2'
  | 'pin'
  | 'power'
  | 'inbox'
  | 'braces'
  | 'ban'
  | 'circle-dollar-sign'
  | 'text-search'
  | 'square-function'
  | 'chevron-left'
  | 'list'
  | 'maximize-2'
  | 'minimize-2'
  | 'info'
  | 'tally-5'
  | 'tag'
  | 'corner-down-right'
  | 'ellipsis';

export function Icon({ name }: { name: IconName }) {
  return (
    <svg className="i" aria-hidden="true">
      <use href={`/icons.svg#${name}`} />
    </svg>
  );
}

/** The Lotaki mark: three sheets of cut paper that make an L. */
export function Mark() {
  return (
    <svg viewBox="0 0 36 36" aria-hidden="true">
      <path fill="#2a93a3" d="M3 3h11.5v8A10.5 10.5 0 0 0 25 21.5h8V33H13A10 10 0 0 1 3 23z" />
      <path fill="#f3b65f" d="M17 3h7.5v3A5.5 5.5 0 0 0 30 11.5h3V19h-8a8 8 0 0 1-8-8z" />
      <path fill="#e2543f" d="M27 3h6v6h-3a3 3 0 0 1-3-3z" />
    </svg>
  );
}
