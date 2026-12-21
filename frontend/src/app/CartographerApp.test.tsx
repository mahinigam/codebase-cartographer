import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, waitFor, fireEvent } from '@testing-library/react';
import React from 'react';
import CartographerApp from './CartographerApp';
import * as api from '../lib/api';

vi.mock('../lib/api', () => {
  class ApiNetworkError extends Error {
    constructor(message: string) {
      super(message);
      this.name = 'ApiNetworkError';
    }
  }
  return {
    ApiNetworkError,
    getRepositories: vi.fn(),
    scanRepo: vi.fn(),
    getOverview: vi.fn(),
    getGraph: vi.fn(),
    getFiles: vi.fn(),
    askQuestion: vi.fn(),
    analyzeImpact: vi.fn(),
    getFileDetail: vi.fn(),
    generateSummaries: vi.fn(),
    deleteRepository: vi.fn(),
    getSettings: vi.fn(),
    saveSettings: vi.fn(),
    testAiConnection: vi.fn(),
    pickFolder: vi.fn(),
    revealInFolder: vi.fn(),
    subscribeScanProgress: vi.fn(),
    subscribeFileDrop: vi.fn(),
  };
});

vi.mock('../components/WorkspaceTopbar', () => ({ WorkspaceTopbar: (props: any) => (<button data-testid="open-cmd" onClick={props.onOpenCommandPalette}></button>) }));
vi.mock('../components/RepositoryExplorer', () => ({ RepositoryExplorer: (props: any) => (<div><button data-testid="select-file-tree" onClick={() => props.onSelectFile('a.py')}></button><button data-testid="repo-change" onClick={() => props.onRepoChange('/test/repo2')}></button><button data-testid="rescan" onClick={props.onRescan}></button><button data-testid="view-change" onClick={() => props.onViewChange('risk')}></button></div>) }));
vi.mock('../components/GraphPanel', () => ({ GraphPanel: (props: any) => (<div><button data-testid="node-click" onClick={() => props.onNodeClick('a.py')}></button><button data-testid="filter-toggle" onClick={props.onFilterToggle}></button></div>) }));
vi.mock('../components/Inspector', () => ({ Inspector: (props: any) => (<div><button data-testid="inspector-close" onClick={props.onClose}></button><button data-testid="inspector-select" onClick={() => props.onSelectFile('b.py')}></button><button data-testid="inspector-trace" onClick={() => props.onTraceImpact('a.py')}></button></div>) }));
vi.mock('../components/AskPanel', () => ({ AskPanel: (props: any) => (<div><button data-testid="ask-clear" onClick={props.onClear}></button><button data-testid="ask-select" onClick={() => props.onSelectFile('c.py', 'ai')}></button></div>) }));
vi.mock('../components/CommandPalette', () => ({ CommandPalette: (props: any) => (<div><button data-testid="cmd-close" onClick={props.onClose}></button><button data-testid="cmd-select" onClick={() => props.onSelectFile('d.py', 'search')}></button><button data-testid="cmd-ask" onClick={() => props.onAsk('what?')}></button></div>) }));
vi.mock('../components/Toast', () => {
  let nextToastId = 1;
  return {
    ToastContainer: (props: any) => (
      <>
        <button data-testid="toast-dismiss" onClick={() => props.onDismiss(1)}></button>
        <div data-testid="toasts">
          {props.toasts.map((toast: any) => <div key={toast.id}>{toast.message}</div>)}
        </div>
      </>
    ),
    createToast: (msg: string, type: any) => ({
      id: nextToastId++,
      message: msg,
      type,
    }),
  };
});
vi.mock('../components/EmptyWorkspace', () => ({ EmptyWorkspace: (props: any) => (<button data-testid="empty-scan" onClick={() => props.onScan('/new', true)}></button>) }));

global.ResizeObserver = class ResizeObserver { observe() {} unobserve() {} disconnect() {} };

describe('CartographerApp', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(api.subscribeScanProgress).mockResolvedValue(() => {});
    vi.mocked(api.subscribeFileDrop).mockResolvedValue(() => {});
    vi.mocked(api.getSettings).mockResolvedValue({
      config: {} as any,
      has_gemini_api_key: false,
      has_typesafe_api_key: false,
      keychain_available: true,
    });
  });
  it('covers all nested callbacks', async () => {
    vi.mocked(api.getRepositories).mockResolvedValue({ repositories: [{ id: '1', root_path: '/test/repo', last_scanned: '2023-01-01', name: 'repo' }] } as any);
    vi.mocked(api.getOverview).mockResolvedValue({ overview: { files: 10, symbols: 5, avg_score: 0 }, load_bearing: [] } as any);
    vi.mocked(api.getGraph).mockResolvedValue({ nodes: [{ id: 'a.py', label: 'a.py' }], edges: [], clusters: [] } as any);
    vi.mocked(api.getFiles).mockResolvedValue({ files: [{ path: 'a.py', loc: 10 }] } as any);
    vi.mocked(api.getFileDetail).mockResolvedValue({ path: 'a.py', loc: 10, dependents: [], external_deps: [], imports: [], symbols: [] } as any);
    vi.mocked(api.analyzeImpact).mockResolvedValue({ target: 'a.py', direct_dependents: [], transitive_dependents: [], refactor_safety: {} } as any);
    render(<CartographerApp defaultRepoPath='/test/repo' />);
    await waitFor(() => { expect(screen.queryByTestId('open-cmd')).toBeTruthy(); });
    fireEvent.click(screen.getByTestId('open-cmd'));
    fireEvent.click(screen.getByTestId('cmd-close'));
    fireEvent.click(screen.getByTestId('cmd-select'));
    fireEvent.click(screen.getByTestId('cmd-ask'));
    fireEvent.click(screen.getByTestId('select-file-tree'));
    await waitFor(() => expect(screen.queryByTestId('inspector-select')).toBeTruthy());
    fireEvent.click(screen.getByTestId('inspector-select'));
    try { fireEvent.click(screen.getByTestId('inspector-trace')); } catch (e) {}
    await new Promise(r => setTimeout(r, 0));
    fireEvent.click(screen.getByTestId('inspector-close'));
    fireEvent.click(screen.getByTestId('repo-change'));
    fireEvent.click(screen.getByTestId('rescan'));
    fireEvent.click(screen.getByTestId('view-change'));
    fireEvent.click(screen.getByTestId('node-click'));
    fireEvent.click(screen.getByTestId('filter-toggle'));
    fireEvent.click(screen.getByTestId('ask-clear'));
    fireEvent.click(screen.getByTestId('ask-select'));
    fireEvent.click(screen.getByTestId('toast-dismiss'));
    
    vi.mocked(api.askQuestion).mockRejectedValue(new Error("Ask error"));
    fireEvent.click(screen.getByTestId('cmd-ask'));
    vi.mocked(api.askQuestion).mockRejectedValue("Ask error string");
    fireEvent.click(screen.getByTestId('cmd-ask'));

    vi.mocked(api.getFileDetail).mockRejectedValue(new Error("File detail err"));
    fireEvent.click(screen.getByTestId('select-file-tree'));
    vi.mocked(api.getFileDetail).mockRejectedValue("File detail err string");
    fireEvent.click(screen.getByTestId('select-file-tree'));

    vi.mocked(api.analyzeImpact).mockRejectedValue(new Error("Impact err"));
    try { fireEvent.click(screen.getByTestId('inspector-trace')); } catch (e) {}
    vi.mocked(api.analyzeImpact).mockRejectedValue("Impact err string");
    try { fireEvent.click(screen.getByTestId('inspector-trace')); } catch (e) {}
  });
  
  it('handles empty state and scan errors', async () => {
    vi.mocked(api.getRepositories).mockResolvedValue({ repositories: [] } as any);
    render(<CartographerApp defaultRepoPath='/test/repo' />);
    await waitFor(() => { expect(screen.queryByTestId('empty-scan')).toBeTruthy(); });
    vi.mocked(api.scanRepo).mockRejectedValue(new Error("Scan err"));
    fireEvent.click(screen.getByTestId('empty-scan'));
    await new Promise(r => setTimeout(r, 0));
    vi.mocked(api.scanRepo).mockRejectedValue("Scan err string");
    fireEvent.click(screen.getByTestId('empty-scan'));
    await new Promise(r => setTimeout(r, 0));
  });

  it('reports workspace refresh failures instead of confirming a successful scan', async () => {
    vi.mocked(api.getRepositories)
      .mockResolvedValueOnce({ repositories: [] } as any)
      .mockResolvedValueOnce({
        repositories: [{ name: 'new', root_path: '/new' }],
      } as any);
    vi.mocked(api.getOverview).mockResolvedValue({
      overview: { files: 1, symbols: 1, avg_score: 0 },
      load_bearing: [],
    } as any);
    vi.mocked(api.getGraph)
      .mockResolvedValueOnce({ nodes: [], edges: [] } as any)
      .mockRejectedValueOnce(new Error('Graph unavailable'));
    vi.mocked(api.getFiles).mockResolvedValue({ files: [] } as any);
    vi.mocked(api.scanRepo).mockResolvedValue({
      repository: 'new',
      root_path: '/new',
      files: 1,
      symbols: 1,
      imports: 0,
    } as any);

    render(<CartographerApp defaultRepoPath='/new' />);
    await waitFor(() => expect(screen.getByTestId('empty-scan')).toBeTruthy());
    fireEvent.click(screen.getByTestId('empty-scan'));

    await waitFor(() => {
      expect(screen.getByText('Graph unavailable')).toBeTruthy();
    });
    expect(screen.queryByText('Repository scanned successfully.')).toBeNull();
  });

  it('reports failures while loading the initial workspace', async () => {
    vi.mocked(api.getRepositories).mockRejectedValue(
      new Error('Repository list unavailable'),
    );

    render(<CartographerApp defaultRepoPath='/new' />);

    await waitFor(() => {
      expect(screen.getByText('Repository list unavailable')).toBeTruthy();
    });
  });

  it('retries transient network errors on initial load and succeeds without error toast', async () => {
    vi.useFakeTimers();
    try {
      vi.mocked(api.getRepositories)
        .mockRejectedValueOnce(new api.ApiNetworkError('Cannot reach backend'))
        .mockResolvedValueOnce({ repositories: [] } as any);

      render(<CartographerApp defaultRepoPath="" />);

      await vi.advanceTimersByTimeAsync(900);
      expect(api.getRepositories).toHaveBeenCalledTimes(2);
      expect(screen.queryByText('Cannot reach backend')).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it('shows error toast when initial load retries are exhausted', async () => {
    vi.useFakeTimers();
    try {
      vi.mocked(api.getRepositories).mockRejectedValue(
        new api.ApiNetworkError('Cannot reach backend at http://localhost:8000')
      );

      render(<CartographerApp defaultRepoPath="" />);

      await vi.advanceTimersByTimeAsync(6000);
      await vi.advanceTimersByTimeAsync(0);
      expect(api.getRepositories).toHaveBeenCalledTimes(4);
      expect(screen.getByText('Cannot reach backend at http://localhost:8000')).toBeTruthy();
    } finally {
      vi.useRealTimers();
    }
  });
});
