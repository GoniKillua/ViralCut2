import { createContext, useContext } from 'react';

import type { SessionValue } from './sessionTypes';

export const SessionCtx = createContext<SessionValue | null>(null);

export function useSession(): SessionValue {
  const value = useContext(SessionCtx);
  if (!value) throw new Error('useSession вне SessionProvider');
  return value;
}
