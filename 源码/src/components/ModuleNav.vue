<script setup lang="ts">
/**
 * 左侧竖排「功能模块」导航（照 V1.0《人员管理系统》的摆法）。
 *
 * 原来四个界面是靠人员列表工具栏上的三个按钮 + 面板右上角的 × 来回切，
 * 入口分散、面板一开就把整块界面盖住。现在改成固定在最左边的一条：
 * 点哪个模块就切到哪个，模块面板只盖住右边内容区，这条导航始终在。
 *
 * 分组、组内先后、隐藏哪几个、每组用什么背景色，都由设置决定
 * （设置 › 应用管理），这里只负责画。
 */
import { computed } from 'vue'
import { buildNavBlocks, type ModuleId } from '../lib/modules'

const props = defineProps<{
  active: ModuleId | string
  order: string[]
  groups: Record<string, number>
  styles: string[]
  hidden: string[]
  /** 局域网共享页：只留「看 + 生成」，其余模块不显示 */
  shareMode?: boolean
}>()

const emit = defineEmits<{
  select: [ModuleId]
  openSettings: []
}>()

const blocks = computed(() =>
  buildNavBlocks(props.order, props.groups, props.styles, props.hidden)
)
</script>

<template>
  <nav class="mnav">
    <div class="mtitle">功能模块</div>

    <div
      v-for="b in blocks"
      :key="b.group"
      class="mgroup"
      :class="{ plain: !b.style.hue }"
      :style="b.style.hue ? { '--ng-hue': b.style.hue } : undefined"
    >
      <button
        v-for="it in b.modules"
        :key="it.id"
        type="button"
        class="mbtn"
        :class="{ on: active === it.id }"
        :title="it.hint"
        @click="emit('select', it.id)"
      >
        {{ it.label }}
      </button>
    </div>

    <div class="grow" />

    <button
      v-if="!shareMode"
      type="button"
      class="mbtn plain set"
      title="设置：应用管理、配色、显示、数据目录"
      @click="emit('openSettings')"
    >
      系统设置
    </button>
    <div v-else class="share-note">手机端只能看和生成，改设置请到电脑上</div>
  </nav>
</template>

<style scoped>
.mnav {
  flex: none;
  width: 148px;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px;
  background: var(--panel);
  border-right: 1px solid var(--border);
  min-height: 0;
  overflow-y: auto;
  overflow-x: hidden;
}

.mtitle {
  padding: 2px 8px 0;
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--text-sub);
}

/* 分组：一圈很淡的底色 + 描边，把「证件/人员」和「工具」分开。
   色相由 --ng-hue 注入，按钮 hover / 选中都跟着分组色走 */
.mgroup {
  flex: none;
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 6px;
  border-radius: 10px;
  background: color-mix(in srgb, var(--ng-hue, transparent) 8%, transparent);
  border: 1px solid color-mix(in srgb, var(--ng-hue, transparent) 14%, transparent);
}

.mbtn {
  flex: none;
  display: flex;
  align-items: center;
  justify-content: center;
  height: calc(var(--ctl-h) + 4px);
  padding: 0 10px;
  border: 1px solid transparent;
  border-radius: var(--radius-ctl);
  background: transparent;
  color: var(--text-sub);
  font-size: var(--fs);
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition: background 0.14s, color 0.14s;
}
.mgroup .mbtn:hover {
  background: color-mix(in srgb, var(--ng-hue, var(--text-dim)) 14%, transparent);
  color: var(--text);
}
.mgroup .mbtn.on {
  background: color-mix(in srgb, var(--ng-hue, var(--accent)) 26%, transparent);
  color: color-mix(in srgb, var(--ng-hue, var(--text)) 60%, var(--text));
  font-weight: 600;
}
.mgroup .mbtn.on:hover {
  background: color-mix(in srgb, var(--ng-hue, var(--accent)) 32%, transparent);
}

/* 「无背景」分组：不染色，行为跟原来一样 */
.mgroup.plain {
  padding: 0;
  background: transparent;
  border-color: transparent;
}
.mgroup.plain .mbtn:hover {
  background: var(--card-hi);
  color: var(--text);
}
.mgroup.plain .mbtn.on {
  background: var(--accent-layer, color-mix(in srgb, var(--accent) 24%, transparent));
  color: var(--text);
  font-weight: 600;
}

/* 底部「系统设置」：不归任何分组，不染色 */
.mbtn.set:hover {
  background: var(--card-hi);
  color: var(--text);
}

.share-note {
  padding: 4px 8px;
  font-size: var(--fs-xs, 11px);
  line-height: 1.5;
  color: var(--text-dim);
}

.grow {
  flex: 1;
  min-height: 8px;
}
</style>
