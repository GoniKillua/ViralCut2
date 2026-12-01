import { SessionProvider } from '@/state/session';
import { V2App } from '@/v2/V2App';

export default function App() {
  return (
    <SessionProvider>
      <V2App />
    </SessionProvider>
  );
}
