export interface ModelWithStatus {
  status?: unknown;
}

interface ProviderCommands {
  initialize: string;
  hasAvailableModels: string;
  getAvailableModels: string;
}

const PARAKEET_COMMANDS: ProviderCommands = {
  initialize: 'parakeet_init',
  hasAvailableModels: 'parakeet_has_available_models',
  getAvailableModels: 'parakeet_get_available_models',
};

// Parakeet is the only local engine. 'localWhisper' may still be stored by installs
// that predate Whisper's removal, so it maps to Parakeet as well.
const PROVIDER_COMMANDS: Record<string, ProviderCommands> = {
  parakeet: PARAKEET_COMMANDS,
  localWhisper: PARAKEET_COMMANDS,
};

export function getProviderCommands(provider: string): ProviderCommands | null {
  return PROVIDER_COMMANDS[provider] ?? null;
}

export function hasDownloadingModel(models: ModelWithStatus[]): boolean {
  return models.some(({ status }) => (
    status === 'Downloading'
    || (status !== null && typeof status === 'object' && 'Downloading' in status)
  ));
}
