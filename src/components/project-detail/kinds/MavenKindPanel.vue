<script setup lang="ts">
/** Maven tool section for Java/Maven projects (dependency:resolve = install). */

defineProps<{
  installRunning: boolean
}>()

const emit = defineEmits<{
  (e: 'install'): void
}>()
</script>

<template>
  <p class="section-hint">
    Java · Maven 项目；任务见下方列表（Spring Boot 工程提供 mvn spring-boot:run，配置 exec-maven-plugin 的工程提供 mvn exec:java；package / test 为编译类会限流排队）；未检测到 mvn 时会提示安装
  </p>
  <button
    class="install-btn"
    :class="{ running: installRunning }"
    title="解析并下载 pom.xml 依赖（mvn dependency:resolve）"
    @click="emit('install')"
  >
    {{ installRunning ? '停止下载' : 'mvn dependency:resolve · 下载依赖' }}
  </button>
</template>

<style scoped>
.section-hint {
  font-size: 12px;
  color: rgba(186, 210, 240, 0.45);
  margin: -4px 0 12px;
}

.install-btn {
  width: 100%;
  padding: 10px;
  background: rgba(251, 113, 133, 0.16);
  color: #fb7185;
  border: 1px solid rgba(251, 113, 133, 0.38);
  border-radius: 6px;
  font-size: 13px;
  font-weight: 600;
  cursor: pointer;
  font-family: inherit;
}

.install-btn:hover {
  background: rgba(251, 113, 133, 0.26);
}

.install-btn.running {
  background: rgba(251, 191, 36, 0.16);
  color: #fbbf24;
  border-color: rgba(251, 191, 36, 0.4);
}
</style>
