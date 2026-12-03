import { afterAll, afterEach, beforeEach, describe, expect, mock, test } from 'bun:test';
import { useEffect } from 'react';
import { act, create, type ReactTestRenderer } from 'react-test-renderer';

const originalCore = { ...await import('@tauri-apps/api/core') };
const originalToast = { ...await import('sonner') };
const originalNavigation = { ...await import('next/navigation') };
afterAll(() => {
  mock.module('@tauri-apps/api/core', () => originalCore);
  mock.module('sonner', () => originalToast);
  mock.module('next/navigation', () => originalNavigation);
});

let selectedMeeting = 'meeting-a';
mock.module('next/navigation', () => ({
  usePathname: () => '/meeting-details', useRouter: () => ({}),
  useSearchParams: () => new URLSearchParams({ id: selectedMeeting }),
}));
mock.module('../../src/contexts/RecordingStateContext', () => ({ useRecordingState: () => ({ isRecording: false }) }));
const notify = mock(() => {});
mock.module('sonner', () => ({ toast: { info: notify, error: notify, success: notify, warning: notify } }));
const metadata = (id: string) => ({ id, title: id, created_at: '2026-09-01', updated_at: '2026-09-01' });
let readMetadata: (id: string) => Promise<unknown>;
let readTranscripts: (id: string) => Promise<unknown>;
const transcriptPage = {
  transcripts: [{ id: 'transcript', text: 'Meeting transcript', timestamp: '00:00' }], total_count: 1, has_more: false,
};
const invoke = mock(async (command: string, args?: Record<string, unknown>): Promise<unknown> => {
  if (command === 'api_get_meetings') return [];
  if (command === 'api_get_meeting_metadata') return readMetadata(args!.meetingId as string);
  if (command === 'api_get_meeting_transcripts') return readTranscripts(args!.meetingId as string);
  throw new Error(`Unexpected command: ${command}`);
});
mock.module('@tauri-apps/api/core', () => ({ ...originalCore, invoke }));
const { SidebarProvider } = await import('../../src/components/Sidebar/SidebarProvider');
const { useMeetingData } = await import('../../src/hooks/meeting-details/useMeetingData');

// Use a lightweight content view around the actual route, transcript loader and state hook.
let mounts = 0;
function TranscriptOnlyView(props: any) {
  const data = useMeetingData(props);
  useEffect(() => { mounts += 1; }, []);
  return <output>{props.meeting.id}:{data.transcripts.length}</output>;
}
mock.module('../../src/app/meeting-details/page-content', () => ({ default: TranscriptOnlyView }));
const { default: MeetingDetails } = await import('../../src/app/meeting-details/page');

let renderer: ReactTestRenderer | undefined;
beforeEach(() => {
  selectedMeeting = 'meeting-a';
  readMetadata = async id => metadata(id);
  readTranscripts = async () => transcriptPage;
  mounts = 0; invoke.mockClear(); notify.mockClear();
});
afterEach(async () => {
  if (renderer) await act(async () => renderer!.unmount());
  renderer = undefined;
});
async function show() {
  await act(async () => {
    const view = <SidebarProvider><MeetingDetails /></SidebarProvider>;
    if (renderer) renderer.update(view); else renderer = create(view);
  });
}
const text = () => JSON.stringify(renderer!.toJSON());

describe('meeting route transcript refresh', () => {
  test('navigation waits for the new meeting first transcript page before mounting its view', async () => {
    await show();
    expect(text()).toContain('meeting-a');
    selectedMeeting = 'meeting-b';
    let resolvePage!: (value: unknown) => void;
    readTranscripts = () => new Promise(resolve => { resolvePage = resolve; });
    await show();
    expect(renderer!.root.findAllByType('output')).toHaveLength(0);
    expect(mounts).toBe(1);
    await act(async () => { resolvePage(transcriptPage); });
    expect(text()).toContain('meeting-b');
    expect(text()).not.toContain('meeting-a');
    expect(mounts).toBe(2);
  });
});
