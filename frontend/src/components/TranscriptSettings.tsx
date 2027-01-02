import { ParakeetModelManager } from './ParakeetModelManager';

export interface TranscriptModelProps {
    provider: 'parakeet';
    model: string;
}

export interface TranscriptSettingsProps {
    transcriptModelConfig: TranscriptModelProps;
    setTranscriptModelConfig: (config: TranscriptModelProps) => void;
    onModelSelect?: () => void;
}

export function TranscriptSettings({ transcriptModelConfig, setTranscriptModelConfig, onModelSelect }: TranscriptSettingsProps) {
    return (
        <div className="pb-6">
            <ParakeetModelManager
                selectedModel={transcriptModelConfig.model}
                onModelSelect={(model) => {
                    setTranscriptModelConfig({ provider: 'parakeet', model });
                    onModelSelect?.();
                }}
                autoSave={true}
            />
        </div>
    );
}
