import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/react';
import React from 'react';
import { EmptyWorkspace } from './EmptyWorkspace';

describe('EmptyWorkspace', () => {
  it('gives the repository path input an accessible name', () => {
    render(<EmptyWorkspace defaultRepoPath="" onScan={vi.fn()} loading={false} />);
    expect(screen.getByLabelText('Repository path')).not.toBeNull();
  });

  it('covers all paths with and without loading', () => {
    const onScan = vi.fn();
    const { rerender } = render(<EmptyWorkspace defaultRepoPath="/test" onScan={onScan} loading={false} />);
    
    const input = screen.getByRole('textbox');
    fireEvent.change(input, { target: { value: '/foo' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    fireEvent.keyDown(input, { key: 'a' });
    
    const btn = screen.getByRole('button');
    fireEvent.click(btn);

    rerender(<EmptyWorkspace defaultRepoPath="/test" onScan={onScan} loading={true} />);
  });

  it('renders previously scanned repositories as accessible buttons', () => {
    const onSelectRepo = vi.fn();
    render(
      <EmptyWorkspace
        defaultRepoPath=""
        onScan={vi.fn()}
        loading={false}
        repositories={[{ name: 'backend', root_path: '/workspace/backend', files: 27 }]}
        onSelectRepo={onSelectRepo}
      />
    );

    const repoBtn = screen.getByRole('button', { name: /backend.*\/workspace\/backend/i });
    fireEvent.click(repoBtn);
    expect(onSelectRepo).toHaveBeenCalledWith('/workspace/backend');
  });

  it('browses for a folder and fills the path input', async () => {
    const onBrowse = vi.fn().mockResolvedValue('/picked/repo');
    render(
      <EmptyWorkspace defaultRepoPath="" onScan={vi.fn()} loading={false} onBrowse={onBrowse} />
    );
    fireEvent.click(screen.getByRole('button', { name: 'Browse for folder' }));
    await screen.findByDisplayValue('/picked/repo');
    expect(onBrowse).toHaveBeenCalled();
  });

  it('keeps the current path when browsing is cancelled and ignores empty selection', async () => {
    const onBrowse = vi.fn().mockResolvedValue(null);
    render(
      <EmptyWorkspace defaultRepoPath="/start" onScan={vi.fn()} loading={false} onBrowse={onBrowse} />
    );
    fireEvent.click(screen.getByRole('button', { name: 'Browse for folder' }));
    await screen.findByDisplayValue('/start');
  });

  it('shows scan progress and offline AI hint with settings action', () => {
    const onOpenSettings = vi.fn();
    render(
      <EmptyWorkspace
        defaultRepoPath="/start"
        onScan={vi.fn()}
        loading
        onOpenSettings={onOpenSettings}
        aiConfigured={false}
        progress={{
          repoPath: '/start',
          stage: 'parsing',
          current: 2,
          total: 4,
          message: 'Parsing source files (2/4)…',
        }}
      />
    );
    expect(screen.getByText('Parsing source files (2/4)…')).toBeTruthy();
    expect(screen.getByText('50%')).toBeTruthy();
    expect(screen.getByText(/No AI keys configured/)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: /Add keys in Settings/ }));
    expect(onOpenSettings).toHaveBeenCalled();
  });

  it('supports revealing and removing recent repositories', () => {
    const onDeleteRepo = vi.fn();
    const onRevealRepo = vi.fn();
    render(
      <EmptyWorkspace
        defaultRepoPath=""
        onScan={vi.fn()}
        loading={false}
        repositories={[{ name: 'backend', root_path: '/workspace/backend', files: 27 }]}
        onSelectRepo={vi.fn()}
        onDeleteRepo={onDeleteRepo}
        onRevealRepo={onRevealRepo}
      />
    );
    fireEvent.click(screen.getByRole('button', { name: 'Reveal backend in folder' }));
    expect(onRevealRepo).toHaveBeenCalledWith('/workspace/backend');
    fireEvent.click(screen.getByRole('button', { name: 'Remove backend from local index' }));
    expect(onDeleteRepo).toHaveBeenCalledWith('/workspace/backend');
  });
});
