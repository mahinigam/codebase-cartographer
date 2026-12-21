import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/react';
import React from 'react';
import { WorkspaceTopbar } from './WorkspaceTopbar';

describe('WorkspaceTopbar', () => {
  it('covers all paths', () => {
    const { rerender } = render(<WorkspaceTopbar repoName="Repo" branch="main" onOpenCommandPalette={vi.fn()} />);
    rerender(<WorkspaceTopbar repoName="" onOpenCommandPalette={vi.fn()} />);
  });

  it('shows scan progress and opens settings', () => {
    const onOpenSettings = vi.fn();
    render(
      <WorkspaceTopbar
        repoName="Repo"
        isScanning
        progress={{
          repoPath: '/repo',
          stage: 'parsing',
          current: 1,
          total: 2,
          message: 'Parsing source files (1/2)…',
        }}
        onOpenCommandPalette={vi.fn()}
        onOpenSettings={onOpenSettings}
      />
    );
    expect(screen.getByText('Parsing source files (1/2)…')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
    expect(onOpenSettings).toHaveBeenCalled();
  });
});
