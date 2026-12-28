import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';

import { ApiError, type ApiClient } from '../api/client';
import type { SystemStatus } from '../api/types';
import { SystemStatusPage } from './SystemStatusPage';

const OK_STATUS: SystemStatus = {
  app_version: '0.1.0',
  core_version: '0.1.0',
  platform: 'web',
  database_engine: 'mysql',
  connection_state: 'connected',
  schema_version: '1',
};

import { mockClient } from '../test/mockClient';

function clientReturning(result: Promise<SystemStatus>): ApiClient {
  return mockClient({ getSystemStatus: vi.fn(() => result) });
}

describe('SystemStatusPage', () => {
  it('shows a loading state then the status fields on success', async () => {
    const client = clientReturning(Promise.resolve(OK_STATUS));
    render(<SystemStatusPage client={client} />);

    expect(screen.getByRole('status')).toHaveTextContent('Loading');
    expect(await screen.findByText('mysql')).toBeInTheDocument();
    expect(screen.getByText('web')).toBeInTheDocument();
    expect(screen.getAllByText('0.1.0')).toHaveLength(2);
  });

  it('shows an error state with a Retry button when the client fails', async () => {
    const client = clientReturning(
      Promise.reject(new ApiError('database query failed: connection refused', 503)),
    );
    render(<SystemStatusPage client={client} />);

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('connection refused');
    expect(screen.getByRole('button', { name: 'Retry' })).toBeInTheDocument();
  });

  it('retries the request when Retry is clicked', async () => {
    const user = userEvent.setup();
    const getSystemStatus = vi
      .fn<() => Promise<SystemStatus>>()
      .mockRejectedValueOnce(new ApiError('boom', 503))
      .mockResolvedValueOnce(OK_STATUS);
    render(
      <SystemStatusPage
        client={mockClient({
          getSystemStatus: getSystemStatus,
        })}
      />,
    );

    await screen.findByRole('alert');
    await user.click(screen.getByRole('button', { name: 'Retry' }));

    await waitFor(() => expect(getSystemStatus).toHaveBeenCalledTimes(2));
    expect(await screen.findByText('mysql')).toBeInTheDocument();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });
});
