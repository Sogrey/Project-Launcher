<script setup lang="ts">
/**
 * Task list shared by all project kinds. Kind-specific bits (section copy,
 * refresh tooltip) come in via props so new kinds never touch this file.
 */
import type { Project } from '@/stores/project'

const props = defineProps<{
  project: Project
  /** Sorted [(name, displayCommand)] task list. */
  scripts: [string, string][]
  refreshing: boolean
  refreshTitle: string
  hint: string
  isRunning: (name: string) => boolean
  isQueued: (name: string) => boolean
}>()

const emit = defineEmits<{
  (e: 'refresh'): void
  (e: 'start', name: string): void
  (e: 'stop', name: string): void
  (e: 'restart', name: string): void
}>()

function handleScriptClick(name: string) {
  if (props.isRunning(name)) emit('stop', name)
  else emit('start', name)
}
</script>

<template>
  <div class="section">
    <div class="section-head">
      <h3 class="section-title">脚本列表</h3>
      <button
        class="refresh-scripts-btn"
        :disabled="refreshing"
        :title="refreshTitle"
        @click="emit('refresh')"
      >
        {{ refreshing ? '刷新中…' : '刷新' }}
      </button>
    </div>
    <p class="section-hint">{{ hint }}</p>
    <div class="script-list">
      <div v-for="[name, value] in scripts" :key="name" class="script-item">
        <span
          class="status-dot"
          :class="{ running: isRunning(name), queued: isQueued(name) }"
        ></span>
        <span class="script-name">{{ name }}</span>
        <span class="script-value">{{ value }}</span>
        <button
          v-if="isRunning(name) && name !== 'install'"
          class="icon-btn"
          title="重启"
          @click="emit('restart', name)"
        >
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="23 4 23 10 17 10"/><path d="M20.49 15a9 9 0 1 1-2.12-9.36L23 10"/></svg>
        </button>
        <button
          class="icon-btn"
          :class="{ running: isRunning(name), queued: isQueued(name) }"
          :title="isRunning(name) ? '停止' : isQueued(name) ? '取消排队' : '启动'"
          @click="handleScriptClick(name)"
        >
          <svg v-if="isRunning(name)" width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="6" width="12" height="12" rx="1.5"/></svg>
          <svg v-else-if="isQueued(name)" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><line x1="6" y1="6" x2="18" y2="18"/><line x1="18" y1="6" x2="6" y2="18"/></svg>
          <svg v-else width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><polygon points="7 4 20 12 7 20 7 4"/></svg>
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.section-title {
  font-size: 12px;
  font-weight: 700;
  color: rgba(186, 210, 240, 0.55);
  letter-spacing: 0.08em;
  margin: 0 0 12px;
  text-transform: uppercase;
}

.section-hint {
  font-size: 12px;
  color: rgba(186, 210, 240, 0.45);
  margin: -4px 0 12px;
}

.section-head {
  display: flex;
  justify-content: space-between;
  align-items: center;
  margin-bottom: 4px;
}

.refresh-scripts-btn {
  padding: 3px 10px;
  background: rgba(56, 189, 248, 0.1);
  color: #38bdf8;
  border: 1px solid rgba(56, 189, 248, 0.3);
  border-radius: 4px;
  font-size: 11px;
  cursor: pointer;
  font-family: inherit;
}

.refresh-scripts-btn:hover:not(:disabled) {
  background: rgba(56, 189, 248, 0.2);
}

.refresh-scripts-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.script-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.script-item {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 12px;
  background: rgba(12, 22, 40, 0.8);
  border: 1px solid rgba(56, 189, 248, 0.14);
  border-radius: 6px;
}

.script-item:hover {
  border-color: rgba(56, 189, 248, 0.35);
}

.status-dot {
  width: 8px;
  height: 8px;
  border-radius: 2px;
  background: #64748b;
  flex-shrink: 0;
}

.status-dot.running {
  background: #34d399;
  box-shadow: 0 0 6px rgba(52, 211, 153, 0.5);
}

.status-dot.queued {
  background: #fbbf24;
  box-shadow: 0 0 6px rgba(251, 191, 36, 0.45);
}

.script-name {
  font-size: 13px;
  font-weight: 600;
  color: #e8f1ff;
  min-width: 60px;
}

.script-value {
  flex: 1;
  font-size: 12px;
  color: rgba(186, 210, 240, 0.45);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.icon-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  padding: 0;
  border-radius: 5px;
  border: 1px solid rgba(56, 189, 248, 0.35);
  background: rgba(56, 189, 248, 0.14);
  color: #38bdf8;
  cursor: pointer;
  flex-shrink: 0;
  font-family: inherit;
}

.icon-btn:hover {
  background: rgba(56, 189, 248, 0.26);
}

.icon-btn.running {
  border-color: rgba(251, 113, 133, 0.4);
  background: rgba(251, 113, 133, 0.16);
  color: #fb7185;
}

.icon-btn.running:hover {
  background: rgba(251, 113, 133, 0.28);
}

.icon-btn.queued {
  border-color: rgba(251, 191, 36, 0.4);
  background: rgba(251, 191, 36, 0.14);
  color: #fbbf24;
}

.icon-btn.queued:hover {
  background: rgba(251, 191, 36, 0.24);
}
</style>
