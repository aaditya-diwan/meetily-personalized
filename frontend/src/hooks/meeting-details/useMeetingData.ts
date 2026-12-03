import { useState } from 'react';

interface UseMeetingDataProps {
  meeting: any;
}

export function useMeetingData({ meeting }: UseMeetingDataProps) {
  const transcripts = meeting.transcripts;
  const [meetingTitle, setMeetingTitle] = useState(meeting.title || '+ New Call');

  return {
    transcripts,
    meetingTitle,
    setMeetingTitle,
  };
}
