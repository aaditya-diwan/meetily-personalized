"use client";

import { Button } from '@/components/ui/button';
import { ButtonGroup } from '@/components/ui/button-group';
import { Copy, FileDown, FolderOpen } from 'lucide-react';


interface TranscriptButtonGroupProps {
  transcriptCount: number;
  onCopyTranscript: () => void;
  onExportMarkdown?: () => void;
  onOpenMeetingFolder: () => Promise<void>;
  meetingId?: string;
  meetingFolderPath?: string | null;
  onRefetchTranscripts?: () => Promise<void>;
}


export function TranscriptButtonGroup({
  transcriptCount,
  onCopyTranscript,
  onExportMarkdown,
  onOpenMeetingFolder,
}: TranscriptButtonGroupProps) {
  return (
    <div className="flex items-center justify-center w-full gap-2">
      <ButtonGroup>
        <Button
          variant="outline"
          size="sm"
          className="px-2 @[22rem]:px-3"
          onClick={() => {
            onCopyTranscript();
          }}
          disabled={transcriptCount === 0}
          title={transcriptCount === 0 ? 'No transcript available' : 'Copy Transcript'}
        >
          <Copy />
          <span className="hidden @[22rem]:inline">Copy</span>
        </Button>

        {onExportMarkdown && (
          <Button
            variant="outline"
            size="sm"
            className="px-2 @[22rem]:px-3"
            onClick={() => {
              onExportMarkdown();
            }}
            disabled={transcriptCount === 0}
            title={transcriptCount === 0 ? 'No transcript available' : 'Export to Markdown (.md)'}
          >
            <FileDown />
            <span className="hidden @[22rem]:inline">Export .md</span>
          </Button>
        )}

        <Button
          size="sm"
          variant="outline"
          className="px-2 @[22rem]:px-4"
          onClick={() => {
            onOpenMeetingFolder();
          }}
          title="Open meeting folder (transcript and metadata)"
        >
          <FolderOpen className="@[22rem]:mr-2" size={18} />
          <span className="hidden @[22rem]:inline">Folder</span>
        </Button>
      </ButtonGroup>
    </div>
  );
}
