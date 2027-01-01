<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import {
  useProjectStore,
  packageManagerFor,
  projectTypeBadge,
  projectTypeLabel,
  type PackageManager,
  type Project,
} from '@/stores/project'
import { toastSuccess, toastError } from '@/utils/toast'
import { open } from '@tauri-apps/plugin-shell'

const props = defineProps<{
  project: Project
}>()

const emit = defineEmits<{
  (e: 'close'): void
}>()

const store = useProjectStore()

const IDE_PREF_KEY = 'project-launcher:preferred-ide'

const selectedIdeId = ref('')
const busyExplorer = ref(false)
const busyIde = ref(false)
const refreshingScripts = ref(false)
const customCommandInput = ref('')
const busyCustom = ref(false)

const projectPackageManager = computed({
  get: (): PackageManager => packageManagerFor(props.project),
  set: (pm: PackageManager) => {
    void store.setProjectPackageManager(props.project.path, pm)
  },
})

const runningScripts = computed(() => store.runningScriptsFor(props.project.path))
const isAnyRunning = computed(() => runningScripts.value.length > 0)
const isRust = computed(() => props.project.projectType === 'rust')
const selectedIdeLabel = computed(() => {
  const ide = store.installedIdes.find((i) => i.id === selectedIdeId.value)
  return ide?.name ?? 'IDE'
})

function syncPreferredIde() {
  const list = store.installedIdes
  const preferred = localStorage.getItem(IDE_PREF_KEY) || ''
  if (preferred && list.some((i) => i.id === preferred)) {
    selectedIdeId.value = preferred
  } else if (list.length > 0) {
    selectedIdeId.value = list[0].id
  } else {
    selectedIdeId.value = ''
  }
}
const erroredScripts = computed(() =>
  store.erroredRunList
    .filter((run) => run.project.path === props.project.path)
    .map((run) => run.script),
)

/** Status table rows: running + queued + errored scripts. */
const statusRows = computed(() => {
  const rows: {
    script: string
    label: string
    status: 'running' | 'queued' | 'errored'
    statusText: string
    ports: string[]
  }[] = []
  const seen = new Set<string>()

  for (const script of runningScripts.value) {
    seen.add(script)
    const id = store.runIdFor(props.project.path, script)
    const run = store.runningRuns.get(id)
    rows.push({
      script,
      label: run?.label || script,
      status: 'running',
      statusText: '运行中',
      ports: store.portsForRun(id),
    })
  }

  for (const item of store.heavyQueue) {
    if (item.project.path !== props.project.path || seen.has(item.script)) continue
    seen.add(item.script)
    rows.push({
      script: item.script,
      label: item.script,
      status: 'queued',
      statusText: '等待中',
      ports: [],
    })
  }

  for (const script of erroredScripts.value) {
    if (seen.has(script)) continue
    const id = store.runIdFor(props.project.path, script)
    const run = store.erroredRuns.get(id)
    rows.push({
      script,
      label: run?.label || script,
      status: 'errored',
      statusText: '已停止',
      ports: [],
    })
  }

  return rows
})

const recommendedScripts = computed(() => {
  const priority = ['dev', 'serve', 'start', 'build']
  const sorted = [...props.project.scripts].sort((a, b) => {
    const indexA = priority.indexOf(a[0])
    const indexB = priority.indexOf(b[0])
    if (indexA === -1 && indexB === -1) return a[0].localeCompare(b[0])
    if (indexA === -1) return 1
    if (indexB === -1) return -1
    return indexA - indexB
  })
  return sorted
})

function isScriptRunning(script: string) {
  return store.isScriptRunning(props.project.path, script)
}

async function loadInstalledIdes() {
  await store.ensureInstalledIdes()
  syncPreferredIde()
}

watch(selectedIdeId, (id) => {
  if (id) localStorage.setItem(IDE_PREF_KEY, id)
})

watch(
  () => store.installedIdes,
  () => syncPreferredIde(),
  { deep: true }
)

onMounted(() => {
  void loadInstalledIdes()
})

async function openUrl(port: string) {
  await open(`http://localhost:${port}`)
}

async function handleOpenExplorer() {
  if (busyExplorer.value) return
  busyExplorer.value = true
  try {
    await invoke('open_in_explorer', { path: props.project.path })
  } catch (e) {
    toastError(e instanceof Error ? e.message : '打开目录失败')
  } finally {
    busyExplorer.value = false
  }
}

async function handleOpenIde() {
  if (busyIde.value) return
  if (!selectedIdeId.value) {
    toastError('未检测到已安装的 IDE')
    return
  }
  busyIde.value = true
  try {
    await invoke('open_in_ide', {
      path: props.project.path,
      ideId: selectedIdeId.value,
    })
    toastSuccess(`已在 ${selectedIdeLabel.value} 中打开`)
  } catch (e) {
    toastError(e instanceof Error ? e.message : '用 IDE 打开失败')
  } finally {
    busyIde.value = false
  }
}

function isScriptQueued(script: string) {
  return store.isScriptQueued(props.project.path, script)
}

async function handleScriptClick(script: string) {
  try {
    if (isScriptQueued(script)) {
      await store.stopProject(props.project, script)
      return
    }
    if (isScriptRunning(script)) {
      await store.stopProject(props.project, script)
      toastSuccess(`已停止 ${script}`)
      return
    }
    const result = await store.startProject(props.project, script)
    if (result.queued) {
      // store already toasted queue position
    } else if (!result.success) {
      if (result.message && result.message !== '已取消') {
        toastError(result.message || '启动失败')
      }
    } else if (result.project_id) {
      store.focusRunIfIdle(result.project_id)
    }
  } catch (e) {
    toastError(e instanceof Error ? e.message : '操作失败')
  }
}

async function handleRestart(script: string) {
  try {
    const result = await store.restartProject(props.project, script)
    if (!result.success) {
      toastError(result.message || '重启失败')
    } else {
      toastSuccess(`已重启 ${script}`)
      if (result.project_id) store.focusRunIfIdle(result.project_id)
    }
  } catch (e) {
    toastError(e instanceof Error ? e.message : '重启失败')
  }
}

async function handleInstall() {
  try {
    if (isScriptRunning('install')) {
      await store.stopProject(props.project, 'install')
      toastSuccess('已停止安装')
      return
    }
    const result = await store.installProject(props.project)
    if (!result.success) {
      toastError(result.message || '安装失败')
    } else {
      toastSuccess('开始安装依赖')
      if (result.project_id) store.focusRunIfIdle(result.project_id)
    }
  } catch (e) {
    toastError(e instanceof Error ? e.message : '安装失败')
  }
}

async function handleStopScript(script: string) {
  try {
    const run = store.runningRuns.get(store.runIdFor(props.project.path, script))
    await store.stopProject(props.project, script)
    toastSuccess(`已停止 ${run?.label || script}`)
  } catch (e) {
    toastError(e instanceof Error ? e.message : '停止失败')
  }
}

async function handleStopAllScripts() {
  try {
    await store.stopAllScriptsForProject(props.project)
    toastSuccess('已停止全部脚本')
  } catch (e) {
    toastError(e instanceof Error ? e.message : '停止失败')
  }
}

async function runCustomCommand(project: Project, command: string) {
  const result = await store.startCustomCommand(project, command)
  if (result.success) {
    toastSuccess('自定义命令已启动')
    if (result.project_id) store.focusRunIfIdle(result.project_id)
  }
  return result
}

async function handleRunCustomCommand() {
  const command = customCommandInput.value.trim()
  if (!command || busyCustom.value) return
  busyCustom.value = true
  try {
    const result = await runCustomCommand(props.project, command)
    if (result.success) customCommandInput.value = ''
  } catch (e) {
    toastError(e instanceof Error ? e.message : '启动失败')
  } finally {
    busyCustom.value = false
  }
}

async function handleRefreshScripts() {
  if (refreshingScripts.value) return
  refreshingScripts.value = true
  const before = props.project.scripts.map(([name, cmd]) => `${name}\0${cmd}`).join('\n')
  try {
    const updated = await store.refreshProjectFromDisk(props.project.path)
    if (!updated) {
      toastError('刷新失败，请确认 package.json 仍存在')
      return
    }
    const after = updated.scripts.map(([name, cmd]) => `${name}\0${cmd}`).join('\n')
    toastSuccess(before === after ? '脚本列表已是最新' : '脚本列表已更新')
  } catch (e) {
    toastError(e instanceof Error ? e.message : '刷新失败')
  } finally {
    refreshingScripts.value = false
  }
}

async function handleRemove() {
  if (
    !window.confirm(
      `确定从工作区移除「${props.project.name}」？\n不会删除磁盘上的文件；若有脚本在运行会先全部停止。`
    )
  ) {
    return
  }
  try {
    await store.removeProject(props.project)
    toastSuccess('项目已删除')
    emit('close')
  } catch {
    // store already shows error
  }
}
</script>

<template>
  <div class="detail-overlay" @click.self="emit('close')">
    <div class="detail-panel">
      <div class="detail-header">
        <div class="project-header">
          <span class="status-indicator" :class="{ running: isAnyRunning }"></span>
          <div class="project-title-block">
            <div class="title-row">
              <h2 class="project-name">{{ project.name }}</h2>
              <span
                class="type-badge"
                :class="project.projectType === 'rust' ? 'rust' : 'node'"
                :title="projectTypeBadge(project) + ' 项目'"
              >
                {{ projectTypeBadge(project) }}
              </span>
              <span class="type-arch-label">{{ projectTypeLabel(project) }}</span>
              <button
                v-if="isAnyRunning"
                class="action-btn stop header-stop-all"
                @click="handleStopAllScripts"
              >
                停止全部
              </button>
              <button class="action-btn danger header-remove" @click="handleRemove">
                从工作区移除
              </button>
            </div>
            <p class="project-path">{{ project.path }}</p>
            <div class="path-actions">
              <button
                class="path-action-btn"
                :disabled="busyExplorer"
                title="在资源管理器中打开项目目录"
                @click="handleOpenExplorer"
              >
                打开目录
              </button>
              <div class="ide-open-group">
                <select
                  v-model="selectedIdeId"
                  class="ide-select"
                  :disabled="store.idesLoading || store.installedIdes.length === 0"
                  title="选择已安装的 IDE"
                >
                  <option v-if="store.idesLoading" value="" disabled>检测 IDE 中…</option>
                  <option v-else-if="store.installedIdes.length === 0" value="" disabled>
                    未检测到 IDE
                  </option>
                  <option
                    v-for="ide in store.installedIdes"
                    :key="ide.id"
                    :value="ide.id"
                    :title="ide.path"
                  >
                    {{ ide.name }}
                  </option>
                </select>
                <button
                  class="path-action-btn ide-open-btn"
                  :disabled="busyIde || !selectedIdeId"
                  title="用所选 IDE 打开项目目录"
                  @click="handleOpenIde"
                >
                  在 IDE 中打开
                </button>
              </div>
            </div>
          </div>
        </div>
        <button class="close-btn" @click="emit('close')">
          <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <line x1="18" y1="6" x2="6" y2="18"/>
            <line x1="6" y1="6" x2="18" y2="18"/>
          </svg>
        </button>
      </div>

      <div class="detail-body">
        <div class="section status-section">
          <h3 class="section-title">运行状态</h3>
          <div class="status-table-wrap">
            <table class="status-table">
              <thead>
                <tr>
                  <th>命令</th>
                  <th>状态</th>
                  <th>访问地址</th>
                  <th>操作</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="row in statusRows" :key="row.script">
                  <td class="col-cmd" :title="row.label">{{ row.label }}</td>
                  <td class="col-status">
                    <span class="status-light" :class="row.status" :title="row.statusText"></span>
                  </td>
                  <td>
                    <div class="col-url">
                      <template v-if="row.ports.length > 0">
                        <button
                          v-for="port in row.ports"
                          :key="port"
                          class="port-tag"
                          @click="openUrl(port)"
                        >
                          http://localhost:{{ port }}
                        </button>
                      </template>
                      <span v-else class="url-empty">—</span>
                    </div>
                  </td>
                  <td class="col-action">
                    <button
                      v-if="row.status === 'running'"
                      class="icon-btn danger"
                      title="停止"
                      @click="handleStopScript(row.script)"
                    >
                      <svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="6" width="12" height="12" rx="1.5"/></svg>
                    </button>
                    <button
                      v-else-if="row.status === 'queued'"
                      class="icon-btn warn"
                      title="取消排队"
                      @click="store.cancelQueued(project.path, row.script)"
                    >
                      <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><line x1="6" y1="6" x2="18" y2="18"/><line x1="18" y1="6" x2="6" y2="18"/></svg>
                    </button>
                    <button
                      v-else
                      class="icon-btn muted"
                      title="清除记录"
                      @click="store.clearError(store.runIdFor(project.path, row.script))"
                    >
                      <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><line x1="6" y1="6" x2="18" y2="18"/><line x1="18" y1="6" x2="6" y2="18"/></svg>
                    </button>
                  </td>
                </tr>
                <tr v-if="statusRows.length === 0">
                  <td colspan="4" class="empty-row">暂无运行中的命令</td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>

        <div class="section">
          <h3 class="section-title">{{ isRust ? '构建工具' : '包管理器' }}</h3>
          <template v-if="isRust">
            <p class="section-hint">
              Rust 项目 · Cargo；任务（run / check / build / clippy / test 等）见下方列表，build·check 类同样受限流排队
            </p>
            <button
              class="install-btn"
              :class="{ running: isScriptRunning('install') }"
              title="下载依赖，不编译（cargo fetch）"
              @click="handleInstall"
            >
              {{ isScriptRunning('install') ? '停止 fetch' : 'cargo fetch · 下载依赖' }}
            </button>
          </template>
          <template v-else>
            <p class="section-hint">优先读取 package.json 的 packageManager；否则看锁文件；都没有则默认 npm</p>
            <div class="pm-selector">
              <select v-model="projectPackageManager" class="pm-select-native">
                <option value="npm">npm</option>
                <option value="pnpm">pnpm</option>
                <option value="yarn">yarn</option>
              </select>
            </div>
            <button
              class="install-btn"
              :class="{ running: isScriptRunning('install') }"
              @click="handleInstall"
            >
              {{ isScriptRunning('install') ? '停止安装' : `${projectPackageManager} install` }}
            </button>
          </template>
        </div>

        <div class="section">
          <div class="section-head">
            <h3 class="section-title">脚本列表</h3>
            <button
              class="refresh-scripts-btn"
              :disabled="refreshingScripts"
              :title="isRust ? '重新读取 Cargo.toml' : '重新读取 package.json 中的脚本'"
              @click="handleRefreshScripts"
            >
              {{ refreshingScripts ? '刷新中…' : '刷新' }}
            </button>
          </div>
          <p class="section-hint">
            {{
              isRust
                ? 'Rust 常用 cargo 任务；run 类不限流，build / check / clippy 类超出并发自动排队。日志在右侧查看'
                : `可同时启动多个脚本；仅 build 类有并发上限（默认 ${store.heavyConcurrencyLimit}，超出排队）。dev/start 等不限。日志在右侧查看`
            }}
          </p>
          <div class="script-list">
            <div
              v-for="[name, value] in recommendedScripts"
              :key="name"
              class="script-item"
            >
              <span
                class="status-dot"
                :class="{ running: isScriptRunning(name), queued: isScriptQueued(name) }"
              ></span>
              <span class="script-name">{{ name }}</span>
              <span class="script-value">{{ value }}</span>
              <button
                v-if="isScriptRunning(name) && name !== 'install'"
                class="icon-btn"
                title="重启"
                @click="handleRestart(name)"
              >
                <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="23 4 23 10 17 10"/><path d="M20.49 15a9 9 0 1 1-2.12-9.36L23 10"/></svg>
              </button>
              <button
                class="icon-btn"
                :class="{ running: isScriptRunning(name), queued: isScriptQueued(name) }"
                :title="
                  isScriptRunning(name) ? '停止' : isScriptQueued(name) ? '取消排队' : '启动'
                "
                @click="handleScriptClick(name)"
              >
                <svg v-if="isScriptRunning(name)" width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="6" width="12" height="12" rx="1.5"/></svg>
                <svg v-else-if="isScriptQueued(name)" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><line x1="6" y1="6" x2="18" y2="18"/><line x1="18" y1="6" x2="6" y2="18"/></svg>
                <svg v-else width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><polygon points="7 4 20 12 7 20 7 4"/></svg>
              </button>
            </div>
          </div>
        </div>

        <div class="section">
          <h3 class="section-title">自定义命令</h3>
          <p class="section-hint">
            用于常规脚本之外的一次性命令（初始化、脚手架、全局安装等），在项目目录下执行；不会保存到项目配置。运行后可在上方「运行状态」停止，日志在右侧查看
          </p>
          <div class="custom-command-input-row">
            <input
              v-model="customCommandInput"
              class="custom-command-input"
              placeholder="例如 pnpm dlx shadcn@latest init"
              spellcheck="false"
              @keyup.enter="handleRunCustomCommand"
            />
            <button
              class="custom-command-run-btn"
              :disabled="busyCustom || !customCommandInput.trim()"
              @click="handleRunCustomCommand"
            >
              {{ busyCustom ? '启动中…' : '运行' }}
            </button>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.detail-overlay {
  position: fixed;
  inset: 0;
  background: rgba(0, 0, 0, 0.55);
  display: flex;
  justify-content: flex-end;
  z-index: 100;
  animation: fadeIn 0.2s ease;
}

@keyframes fadeIn {
  from { opacity: 0; }
  to { opacity: 1; }
}

.detail-panel {
  width: min(480px, 100vw);
  height: 100%;
  background: rgba(8, 14, 26, 0.96);
  border-left: 1px solid rgba(56, 189, 248, 0.28);
  box-shadow: -8px 0 40px rgba(56, 189, 248, 0.08);
  display: flex;
  flex-direction: column;
  animation: slideIn 0.25s ease;
  overflow: hidden;
}

@keyframes slideIn {
  from { transform: translateX(100%); }
  to { transform: translateX(0); }
}

.detail-header {
  display: flex;
  justify-content: space-between;
  align-items: flex-start;
  padding: 20px 24px;
  border-bottom: 1px solid rgba(56, 189, 248, 0.14);
  flex-shrink: 0;
}

.project-header {
  display: flex;
  gap: 12px;
  align-items: flex-start;
  min-width: 0;
  flex: 1;
}

.project-title-block {
  min-width: 0;
  flex: 1;
}

.title-row {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
  margin-bottom: 4px;
}

.status-indicator {
  width: 10px;
  height: 10px;
  border-radius: 2px;
  background: #64748b;
  margin-top: 6px;
  flex-shrink: 0;
}

.status-indicator.running {
  background: #34d399;
  box-shadow: 0 0 8px rgba(52, 211, 153, 0.5);
}

.project-name {
  font-size: 18px;
  font-weight: 600;
  color: #e8f1ff;
  margin: 0;
}

.type-badge {
  flex-shrink: 0;
  font-size: 10px;
  font-weight: 700;
  letter-spacing: 0.08em;
  padding: 2px 6px;
  border-radius: 3px;
  line-height: 1.4;
  border: 1px solid rgba(247, 223, 30, 0.4);
  background: rgba(247, 223, 30, 0.1);
  color: #f7df1e;
  user-select: none;
}

.type-badge.rust {
  border-color: rgba(251, 146, 60, 0.45);
  background: rgba(251, 146, 60, 0.12);
  color: #fb923c;
}

.type-arch-label {
  font-size: 12px;
  color: rgba(186, 210, 240, 0.55);
  letter-spacing: 0.02em;
}

.header-remove {
  flex-shrink: 0;
}

.project-path {
  font-size: 12px;
  color: rgba(186, 210, 240, 0.55);
  margin: 0;
  word-break: break-all;
}

.path-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-top: 10px;
}

.ide-open-group {
  display: inline-flex;
  align-items: stretch;
  min-width: 0;
  flex: 1 1 auto;
  max-width: 100%;
  border: 1px solid rgba(56, 189, 248, 0.35);
  border-radius: 6px;
  overflow: hidden;
  background: rgba(56, 189, 248, 0.08);
}

.ide-open-group:focus-within {
  border-color: rgba(56, 189, 248, 0.55);
}

.path-action-btn {
  flex-shrink: 0;
  border: 1px solid rgba(56, 189, 248, 0.35);
  background: rgba(56, 189, 248, 0.08);
  color: #7dd3fc;
  font-size: 12px;
  font-family: inherit;
  padding: 5px 10px;
  border-radius: 6px;
  cursor: pointer;
  transition: background 0.15s, border-color 0.15s;
}

.path-action-btn:hover:not(:disabled) {
  background: rgba(56, 189, 248, 0.16);
  border-color: rgba(56, 189, 248, 0.55);
}

.path-action-btn.primary {
  background: rgba(56, 189, 248, 0.18);
  color: #e0f2fe;
}

.path-action-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

/* Joined control: select + open button share one outline */
.ide-open-group .ide-select {
  min-width: 0;
  flex: 1 1 110px;
  max-width: none;
  border: none;
  border-radius: 0;
  background: transparent;
  color: #c8e0f8;
  font-size: 12px;
  font-family: inherit;
  padding: 5px 8px;
  outline: none;
  box-shadow: none;
}

.ide-open-group .ide-select:disabled {
  opacity: 0.55;
}

/* Keep native dropdown readable (Windows popup inherits select color otherwise). */
.ide-open-group .ide-select,
.ide-open-group .ide-select option {
  color-scheme: dark;
}

.ide-open-group .ide-select option {
  background-color: #0b1220;
  color: #e8f1ff;
}

.ide-open-group .path-action-btn {
  border: none;
  border-left: 1px solid rgba(56, 189, 248, 0.28);
  border-radius: 0;
  background: rgba(56, 189, 248, 0.14);
  white-space: nowrap;
}

.ide-open-group .path-action-btn:hover:not(:disabled) {
  background: rgba(56, 189, 248, 0.24);
  border-color: rgba(56, 189, 248, 0.28);
}

.ide-open-group .path-action-btn:disabled {
  opacity: 0.45;
}

.close-btn {
  background: none;
  border: none;
  color: rgba(186, 210, 240, 0.55);
  cursor: pointer;
  padding: 4px;
  border-radius: 6px;
  flex-shrink: 0;
}

.close-btn:hover {
  background: rgba(56, 189, 248, 0.1);
  color: #e8f1ff;
}

.detail-body {
  flex: 1;
  overflow-y: auto;
  padding: 20px 24px;
  display: flex;
  flex-direction: column;
  gap: 24px;
  min-height: 0;
}

.section-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 12px;
}

.section-head .section-title {
  margin: 0;
}

.section-title {
  font-size: 12px;
  font-weight: 700;
  color: rgba(186, 210, 240, 0.55);
  letter-spacing: 0.08em;
  margin: 0 0 12px;
  text-transform: uppercase;
}

.refresh-scripts-btn {
  flex-shrink: 0;
  border: 1px solid rgba(56, 189, 248, 0.35);
  background: rgba(56, 189, 248, 0.08);
  color: #7dd3fc;
  font-size: 12px;
  font-family: inherit;
  padding: 3px 10px;
  border-radius: 6px;
  cursor: pointer;
  letter-spacing: 0;
  text-transform: none;
  font-weight: 600;
}

.refresh-scripts-btn:hover:not(:disabled) {
  background: rgba(56, 189, 248, 0.16);
  border-color: rgba(56, 189, 248, 0.55);
}

.refresh-scripts-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.section-hint {
  font-size: 12px;
  color: rgba(186, 210, 240, 0.45);
  margin: -4px 0 12px;
}

.status-table-wrap {
  background: rgba(12, 22, 40, 0.8);
  border: 1px solid rgba(56, 189, 248, 0.18);
  border-radius: 8px;
  overflow: hidden;
}

.status-table {
  width: 100%;
  border-collapse: collapse;
  font-size: 13px;
}

.status-table th {
  text-align: left;
  padding: 10px 12px;
  color: rgba(186, 210, 240, 0.55);
  font-weight: 600;
  font-size: 11px;
  letter-spacing: 0.06em;
  background: rgba(56, 189, 248, 0.06);
  border-bottom: 1px solid rgba(56, 189, 248, 0.14);
  white-space: nowrap;
}

.status-table td {
  padding: 10px 12px;
  color: #e8f1ff;
  border-bottom: 1px solid rgba(56, 189, 248, 0.08);
  vertical-align: middle;
}

.status-table tbody tr:last-child td {
  border-bottom: none;
}

.col-cmd {
  font-weight: 600;
  font-family: inherit;
  white-space: nowrap;
  max-width: 180px;
  overflow: hidden;
  text-overflow: ellipsis;
}

.col-action {
  white-space: nowrap;
  width: 1%;
}

.col-status {
  white-space: nowrap;
  width: 1%;
}

/* Indicator lights: green = running, red = stopped, yellow = queued */
.status-light {
  display: inline-block;
  width: 10px;
  height: 10px;
  border-radius: 50%;
  background: #64748b;
  flex-shrink: 0;
  vertical-align: middle;
}

.status-light.running {
  background: #34d399;
  box-shadow: 0 0 8px rgba(52, 211, 153, 0.65);
  animation: pulse-light 2s infinite;
}

.status-light.errored {
  background: #fb7185;
  box-shadow: 0 0 8px rgba(251, 113, 133, 0.6);
}

.status-light.queued {
  background: #fbbf24;
  box-shadow: 0 0 8px rgba(251, 191, 36, 0.55);
  animation: pulse-light 1.6s infinite;
}

@keyframes pulse-light {
  0%, 100% { opacity: 1; }
  50% { opacity: 0.45; }
}

/* Compact icon buttons shared by status table and script list */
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

.icon-btn.danger,
.icon-btn.running {
  border-color: rgba(251, 113, 133, 0.4);
  background: rgba(251, 113, 133, 0.16);
  color: #fb7185;
}

.icon-btn.danger:hover,
.icon-btn.running:hover {
  background: rgba(251, 113, 133, 0.28);
}

.icon-btn.warn,
.icon-btn.queued {
  border-color: rgba(251, 191, 36, 0.4);
  background: rgba(251, 191, 36, 0.14);
  color: #fbbf24;
}

.icon-btn.warn:hover,
.icon-btn.queued:hover {
  background: rgba(251, 191, 36, 0.24);
}

.icon-btn.muted {
  border-color: rgba(148, 163, 184, 0.3);
  background: rgba(148, 163, 184, 0.1);
  color: #94a3b8;
}

.icon-btn.muted:hover {
  background: rgba(148, 163, 184, 0.2);
  color: #e8f1ff;
}

.col-url {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  align-items: center;
}

.url-empty {
  color: rgba(186, 210, 240, 0.4);
}

.empty-row {
  text-align: center;
  color: rgba(186, 210, 240, 0.45);
  padding: 16px 12px !important;
}

.action-btn {
  padding: 6px 14px;
  border-radius: 6px;
  border: none;
  font-size: 12px;
  cursor: pointer;
  font-weight: 600;
  font-family: inherit;
}

.action-btn.danger {
  background: rgba(251, 113, 133, 0.15);
  color: #fb7185;
  border: 1px solid rgba(251, 113, 133, 0.3);
}

.action-btn.danger:hover {
  background: rgba(251, 113, 133, 0.25);
}

.action-btn.stop {
  background: rgba(251, 113, 133, 0.12);
  color: #fb7185;
  border: 1px solid rgba(251, 113, 133, 0.3);
}

.action-btn.stop:hover {
  background: rgba(251, 113, 133, 0.22);
}

.port-tag {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  background: rgba(52, 211, 153, 0.12);
  color: #34d399;
  padding: 4px 10px;
  border-radius: 4px;
  font-size: 12px;
  border: 1px solid rgba(52, 211, 153, 0.3);
  cursor: pointer;
  font-family: inherit;
}

.port-tag:hover {
  background: rgba(52, 211, 153, 0.22);
}

.pm-selector {
  margin-bottom: 10px;
}

.pm-select-native {
  width: 100%;
  padding: 8px 12px;
  background: rgba(12, 22, 40, 0.8);
  border: 1px solid rgba(56, 189, 248, 0.22);
  border-radius: 6px;
  color: #e8f1ff;
  font-size: 14px;
  font-family: inherit;
  color-scheme: dark;
}

.pm-select-native option {
  background-color: #0b1220;
  color: #e8f1ff;
}

.install-btn {
  width: 100%;
  padding: 10px;
  background: rgba(56, 189, 248, 0.18);
  color: #38bdf8;
  border: 1px solid rgba(56, 189, 248, 0.4);
  border-radius: 6px;
  font-size: 13px;
  font-weight: 600;
  cursor: pointer;
  font-family: inherit;
}

.install-btn:hover {
  background: rgba(56, 189, 248, 0.28);
}

.install-btn.running {
  background: rgba(251, 113, 133, 0.18);
  color: #fb7185;
  border-color: rgba(251, 113, 133, 0.4);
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

@media (max-width: 640px) {
  .detail-panel {
    width: 100vw;
  }
}

.custom-command-input-row {
  display: flex;
  gap: 8px;
  margin-bottom: 12px;
}

.custom-command-input {
  flex: 1;
  min-width: 0;
  padding: 8px 10px;
  background: rgba(12, 22, 40, 0.8);
  border: 1px solid rgba(56, 189, 248, 0.22);
  border-radius: 6px;
  color: #e8f1ff;
  font-size: 12px;
  font-family: 'JetBrains Mono', Consolas, monospace;
  outline: none;
}

.custom-command-input:focus {
  border-color: rgba(56, 189, 248, 0.55);
}

.custom-command-input::placeholder {
  color: rgba(186, 210, 240, 0.3);
}

.custom-command-run-btn {
  flex-shrink: 0;
  padding: 8px 16px;
  background: rgba(56, 189, 248, 0.18);
  color: #38bdf8;
  border: 1px solid rgba(56, 189, 248, 0.4);
  border-radius: 6px;
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
  font-family: inherit;
}

.custom-command-run-btn:hover:not(:disabled) {
  background: rgba(56, 189, 248, 0.28);
}

.custom-command-run-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
</style>
