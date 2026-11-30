import React from 'react';
import {
  parseReleaseInlineTokens,
  parseReleaseNotesBlocks,
  type ReleaseInlineToken,
} from '../../lib/releaseNotesParser';

function renderInlineSpans(text: string): React.ReactNode {
  const tokens = parseReleaseInlineTokens(text);
  return tokens.map((tok: ReleaseInlineToken, idx: number) => {
    if (tok.kind === 'bold') {
      return (
        <strong key={idx} className="font-semibold text-kiviInk">
          {tok.text}
        </strong>
      );
    }
    if (tok.kind === 'italic') {
      return (
        <em key={idx} className="italic text-kiviSecondary">
          {tok.text}
        </em>
      );
    }
    if (tok.kind === 'code') {
      return (
        <code
          key={idx}
          className="rounded border border-kiviBorder/60 bg-kiviElevated/75 px-1 py-0.5 font-mono text-[10.5px] text-kiviInk"
        >
          {tok.text}
        </code>
      );
    }
    if (tok.kind === 'link') {
      return (
        <a
          key={idx}
          href={tok.href}
          target="_blank"
          rel="noreferrer"
          className="break-words font-medium text-kiviAccent hover:underline"
        >
          {tok.text}
        </a>
      );
    }
    return <React.Fragment key={idx}>{tok.text}</React.Fragment>;
  });
}

export interface ReleaseNotesViewProps {
  markdown: string | null | undefined;
  emptyFallback?: string;
}

export const ReleaseNotesView: React.FC<ReleaseNotesViewProps> = ({
  markdown,
  emptyFallback = 'Click "Check Again" to fetch the newest release notes and installer assets.',
}) => {
  const trimmed = markdown?.trim() ?? '';
  if (!trimmed) {
    return (
      <p className="text-[11px] leading-relaxed text-kiviMuted">{emptyFallback}</p>
    );
  }

  const blocks = parseReleaseNotesBlocks(trimmed);
  if (blocks.length === 0) {
    return (
      <p className="text-[11px] leading-relaxed text-kiviMuted">{emptyFallback}</p>
    );
  }

  return (
    <div className="space-y-2.5 font-sans text-[11.5px] leading-relaxed text-kiviSecondary">
      {blocks.map((block, bIdx) => {
        switch (block.type) {
          case 'heading': {
            const cls =
              block.level === 1
                ? 'text-sm font-bold text-kiviInk'
                : block.level === 2
                  ? 'pt-1 text-xs font-bold text-kiviInk'
                  : 'pt-0.5 text-[11.5px] font-semibold text-kiviInk';
            return (
              <div key={bIdx} className={cls}>
                {renderInlineSpans(block.text)}
              </div>
            );
          }
          case 'summary':
            return (
              <div
                key={bIdx}
                className="pt-1 text-[11.5px] font-semibold text-kiviInk"
              >
                {renderInlineSpans(block.text)}
              </div>
            );
          case 'callout':
            return (
              <div
                key={bIdx}
                className="rounded-r border-l-2 border-kiviAccent bg-kiviSurface/70 px-3 py-1.5 text-[11px] text-kiviSecondary"
              >
                {renderInlineSpans(block.text)}
              </div>
            );
          case 'divider':
            return <hr key={bIdx} className="my-2 border-t border-kiviBorder/60" />;
          case 'list':
            return (
              <ul key={bIdx} className="space-y-1 text-[11px] text-kiviSecondary">
                {block.items.map((item, iIdx) => (
                  <li
                    key={iIdx}
                    className={`flex items-start gap-2 ${item.indent > 0 ? 'pl-4' : ''}`}
                  >
                    <span
                      aria-hidden="true"
                      className="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-kiviAccent/80"
                    />
                    <span className="min-w-0 flex-1">{renderInlineSpans(item.text)}</span>
                  </li>
                ))}
              </ul>
            );
          case 'table':
            return (
              <div
                key={bIdx}
                className="overflow-x-auto rounded border border-kiviBorder bg-kiviSurface/40"
              >
                <table className="w-full border-collapse text-left text-[10.5px]">
                  <thead>
                    <tr className="border-b border-kiviBorder bg-kiviSurface text-kiviInk">
                      {block.headers.map((h, hIdx) => (
                        <th key={hIdx} className="px-2.5 py-1.5 font-semibold">
                          {renderInlineSpans(h)}
                        </th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {block.rows.map((row, rIdx) => (
                      <tr
                        key={rIdx}
                        className="border-b border-kiviBorder/50 last:border-b-0"
                      >
                        {block.headers.map((_col, cIdx) => (
                          <td key={cIdx} className="px-2.5 py-1.5 align-top text-kiviSecondary">
                            {renderInlineSpans(row[cIdx] ?? '')}
                          </td>
                        ))}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            );
          case 'paragraph':
          default:
            return (
              <p key={bIdx} className="text-[11px] text-kiviSecondary">
                {renderInlineSpans(block.text)}
              </p>
            );
        }
      })}
    </div>
  );
};
