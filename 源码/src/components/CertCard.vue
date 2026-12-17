<script setup lang="ts">
import { onMounted, ref, watch } from 'vue'
import Icon from './Icon.vue'
import type { Cert } from '../types'
import { readImage } from '../api/sys'
import { formatBytes } from '../lib/format'

const props = defineProps<{ cert: Cert; readonly?: boolean }>()
const emit = defineEmits<{
  preview: [Cert]
  rename: [Cert]
  replace: [Cert]
  remove: [Cert]
}>()

const src = ref('')
const failed = ref(false)
const loading = ref(true)

async function load() {
  if (!props.cert.previewable) {
    loading.value = false
    failed.value = true
    return
  }
  try {
    const d = await readImage(props.cert.path, 420)
    src.value = d.dataUrl
  } catch {
    failed.value = true
  } finally {
    loading.value = false
  }
}

onMounted(load)
watch(
  () => props.cert.path,
  () => {
    src.value = ''
    failed.value = false
    loading.value = true
    void load()
  }
)
</script>

<template>
  <div class="cert">
    <div class="thumb" @click="emit('preview', cert)">
      <img v-if="src" :src="src" :alt="cert.certType" />
      <div v-else class="ph">
        <Icon :name="failed ? 'alert' : 'image'" :size="18" />
        <span>{{ loading ? '读取中…' : failed ? '无法预览' : '' }}</span>
      </div>
      <div class="mask">
        <button class="mini" title="查看大图" @click.stop="emit('preview', cert)">
          <Icon name="eye" :size="14" />
        </button>
        <button class="mini" title="改类型" v-if="!readonly" @click.stop="emit('rename', cert)">
          <Icon name="pencil" :size="14" />
        </button>
        <button class="mini" title="换图" v-if="!readonly" @click.stop="emit('replace', cert)">
          <Icon name="image" :size="14" />
        </button>
        <button class="mini danger" title="删除（进回收站）" v-if="!readonly" @click.stop="emit('remove', cert)">
          <Icon name="trash" :size="14" />
        </button>
      </div>
    </div>
    <div class="meta">
      <span class="t ellipsis" :title="cert.certType">{{ cert.certType || '（无类型）' }}</span>
      <span class="s">{{ formatBytes(cert.size) }}</span>
    </div>
  </div>
</template>

<style scoped>
.cert {
  display: flex;
  flex-direction: column;
  gap: 5px;
  min-width: 0;
}

.thumb {
  position: relative;
  aspect-ratio: 4 / 3;
  border-radius: var(--radius-ctl);
  border: 1px solid var(--border);
  background: var(--field);
  overflow: hidden;
  cursor: zoom-in;
}
.thumb img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}
.ph {
  position: absolute;
  inset: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 4px;
  color: var(--text-dim);
  font-size: var(--fs-sm);
}

.mask {
  position: absolute;
  inset: auto 0 0 0;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 4px;
  padding: 5px;
  background: linear-gradient(to top, rgba(8, 9, 14, 0.86), rgba(8, 9, 14, 0));
  opacity: 0;
  transition: opacity 0.14s;
}
.thumb:hover .mask {
  opacity: 1;
}
.mini {
  width: 22px;
  height: 22px;
  display: grid;
  place-items: center;
  padding: 0;
  border-radius: var(--radius-mini);
  border: 1px solid var(--border-hi);
  background: var(--card-hi);
  color: var(--text-sub);
  cursor: pointer;
}
.mini:hover {
  background: var(--card);
  color: var(--text);
  border-color: var(--accent);
}
.mini.danger:hover {
  color: var(--danger);
  border-color: var(--danger);
}

.meta {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 6px;
  min-width: 0;
}
.t {
  font-size: var(--fs-sm);
  color: var(--text-sub);
}
.s {
  flex: none;
  font-size: var(--fs-sm);
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}
</style>
