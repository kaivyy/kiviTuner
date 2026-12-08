import React, { useEffect, useId, useState } from 'react';
import type { HowToUseLanguage, TutorialSceneId } from './howToUseTypes.ts';

type WorkspaceScenesMod = typeof import('./tutorialScenesWorkspace');
type ToolsScenesMod = typeof import('./tutorialScenesTools');

type SceneGroup = 'workspace' | 'tools';

let cachedWorkspaceScenes: WorkspaceScenesMod | null = null;
let cachedToolsScenes: ToolsScenesMod | null = null;
let pendingWorkspaceScenes: Promise<WorkspaceScenesMod> | null = null;
let pendingToolsScenes: Promise<ToolsScenesMod> | null = null;

function resolveSceneGroup(sceneId: TutorialSceneId): SceneGroup {
  if (
    sceneId === 'workspace' ||
    sceneId === 'explorer' ||
    sceneId === 'tables' ||
    sceneId === 'scalar-flag'
  ) {
    return 'workspace';
  }
  return 'tools';
}

function loadWorkspaceScenes(): Promise<WorkspaceScenesMod> {
  if (cachedWorkspaceScenes) return Promise.resolve(cachedWorkspaceScenes);
  if (!pendingWorkspaceScenes) {
    pendingWorkspaceScenes = import('./tutorialScenesWorkspace').then((mod) => {
      cachedWorkspaceScenes = mod;
      return mod;
    });
  }
  return pendingWorkspaceScenes;
}

function loadToolsScenes(): Promise<ToolsScenesMod> {
  if (cachedToolsScenes) return Promise.resolve(cachedToolsScenes);
  if (!pendingToolsScenes) {
    pendingToolsScenes = import('./tutorialScenesTools').then((mod) => {
      cachedToolsScenes = mod;
      return mod;
    });
  }
  return pendingToolsScenes;
}

export interface TutorialCutoutArtProps {
  sceneId: TutorialSceneId;
  lang?: HowToUseLanguage;
  ariaLabel: string;
  activePin: number | null;
  onSelectPin?: (pin: number) => void;
}

/**
 * Super-lightweight, theme-aware cropped UI vector illustrations loaded per scene group
 * (workspace scenes vs reverse/ECU tool scenes) to keep initial modal chunks minimal.
 */
export const TutorialCutoutArt: React.FC<TutorialCutoutArtProps> = ({
  sceneId,
  lang = 'en',
  ariaLabel,
  activePin,
  onSelectPin,
}) => {
  const gradId = `guide-crop-${useId().replace(/:/g, '')}`;
  const group = resolveSceneGroup(sceneId);
  const [workspaceMod, setWorkspaceMod] = useState<WorkspaceScenesMod | null>(() => cachedWorkspaceScenes);
  const [toolsMod, setToolsMod] = useState<ToolsScenesMod | null>(() => cachedToolsScenes);

  useEffect(() => {
    let cancelled = false;
    if (group === 'workspace' && !cachedWorkspaceScenes) {
      void loadWorkspaceScenes().then((mod) => {
        if (!cancelled) setWorkspaceMod(mod);
      });
    } else if (group === 'tools' && !cachedToolsScenes) {
      void loadToolsScenes().then((mod) => {
        if (!cancelled) setToolsMod(mod);
      });
    }
    return () => {
      cancelled = true;
    };
  }, [group]);

  return (
    <svg
      viewBox="0 0 560 270"
      width={560}
      height={270}
      role="img"
      aria-label={ariaLabel}
      className="block h-auto w-full select-none"
    >
      <defs>
        <linearGradient id={gradId} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stopColor="var(--kivi-elevated)" stopOpacity="0.65" />
          <stop offset="100%" stopColor="var(--kivi-bg)" stopOpacity="0.95" />
        </linearGradient>
      </defs>

      <rect x={0} y={0} width={560} height={270} fill={`url(#${gradId})`} />

      {sceneId === 'workspace' && workspaceMod?.renderWorkspaceScene(activePin, onSelectPin)}
      {sceneId === 'explorer' && workspaceMod?.renderExplorerScene(activePin, onSelectPin, lang)}
      {sceneId === 'tables' && workspaceMod?.renderTablesScene(activePin, onSelectPin, lang)}
      {sceneId === 'scalar-flag' && workspaceMod?.renderScalarFlagScene(activePin, onSelectPin, lang)}
      {sceneId === 'hex-reverse' && toolsMod?.renderHexReverseScene(activePin, onSelectPin, lang)}
      {sceneId === 'diff-checksum' && toolsMod?.renderDiffChecksumScene(activePin, onSelectPin, lang)}
      {sceneId === 'telemetry-ecu' && toolsMod?.renderTelemetryEcuScene(activePin, onSelectPin, lang)}
      {sceneId === 'diag-moto-uds' && toolsMod?.renderDiagMotoUdsScene(activePin, onSelectPin)}
    </svg>
  );
};
