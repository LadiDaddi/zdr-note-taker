"use client";

import { Button } from './ui/button';
import { useSafetyModels } from '@/hooks/useSafetyModels';

export function SafetyModelsDownload({ models }: { models: ReturnType<typeof useSafetyModels> }) {
  const { status, downloading, percent, error, download } = models;
  return (
    <div className="space-y-2">
      <Button onClick={download} disabled={downloading || !status}>
        {downloading ? `Downloading ${percent}%` : `Download ${status?.missing_mb ?? ''} MB`}
      </Button>
      {error && <p role="alert" className="text-sm text-red-600">{error}</p>}
    </div>
  );
}

/** Shown to people who finished setup before these models were required. */
export function SafetyModelsPrompt() {
  const models = useSafetyModels();
  if (!models.status || models.status.ready) return null;
  return (
    <div className="fixed top-6 right-6 z-40 w-80 space-y-3 rounded-lg border border-gray-200 bg-white p-4 shadow-lg">
      <p className="font-semibold text-gray-900">Download needed before recording</p>
      <p className="text-sm text-gray-700">
        Speaker labels and personal information removal need two models. They run on this computer.
      </p>
      <SafetyModelsDownload models={models} />
    </div>
  );
}
