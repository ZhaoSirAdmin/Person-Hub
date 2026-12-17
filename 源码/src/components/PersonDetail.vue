<script setup lang="ts">
import { computed } from 'vue'
import Icon from './Icon.vue'
import CertCard from './CertCard.vue'
import type { Cert, Person } from '../types'
import { formatDateTime, idCardAge, idCardBirthday, idCardGender, maskIdCard } from '../lib/format'

const props = defineProps<{ person: Person; maskId: boolean; readonly?: boolean }>()
const emit = defineEmits<{
  close: []
  edit: [Person]
  remove: [Person]
  openFolder: [Person]
  addCert: [Person]
  preview: [Cert]
  renameCert: [Cert]
  replaceCert: [Cert]
  deleteCert: [Cert]
}>()

const initial = computed(() => (props.person.name || '?').slice(0, 1))
</script>

<template>
  <aside class="detail">
    <header>
      <div class="avatar">{{ initial }}</div>
      <div class="who">
        <div class="line1">
          <h2 class="ellipsis">{{ person.name || '（缺姓名）' }}</h2>
          <span v-if="person.missing.length" class="chip is-warn">缺 {{ person.missing.length }}</span>
          <span v-if="person.issues.length" class="chip is-bad">异常 {{ person.issues.length }}</span>
        </div>
        <div class="id mono" :title="person.idCard">
          {{ maskId ? maskIdCard(person.idCard) : person.idCard || '—' }}
        </div>
      </div>
      <button class="icon-btn" title="收起" @click="emit('close')">
        <Icon name="x" :size="15" />
      </button>
    </header>

    <div class="body scroll-y">
      <div class="facts">
        <div class="fact">
          <span>生日</span>
          <b>{{ idCardBirthday(person.idCard) }}</b>
        </div>
        <div class="fact">
          <span>性别</span>
          <b>{{ idCardGender(person.idCard) }}</b>
        </div>
        <div class="fact">
          <span>年龄</span>
          <b>{{ idCardAge(person.idCard) }}</b>
        </div>
      </div>

      <div v-if="person.issues.length" class="notice bad">
        <div class="notice-title"><Icon name="alert" :size="13" /> 需要处理</div>
        <ul>
          <li v-for="(i, k) in person.issues" :key="k">{{ i }}</li>
        </ul>
      </div>

      <div v-if="person.missing.length" class="notice warn">
        <div class="notice-title"><Icon name="info" :size="13" /> 还缺</div>
        <div class="chips">
          <span v-for="m in person.missing" :key="m" class="chip is-warn">{{ m }}</span>
        </div>
      </div>

      <div class="certs-head">
        <span class="h">证件 <i>{{ person.certs.length }}</i></span>
        <button v-if="!readonly" class="btn btn-sm" @click="emit('addCert', person)">
          <Icon name="plus" :size="13" />添加证件
        </button>
      </div>

      <div v-if="person.certs.length" class="grid">
        <CertCard
          v-for="c in person.certs"
          :key="c.fileName"
          :cert="c"
          :readonly="readonly"
          @preview="emit('preview', $event)"
          @rename="emit('renameCert', $event)"
          @replace="emit('replaceCert', $event)"
          @remove="emit('deleteCert', $event)"
        />
      </div>
      <div v-else class="none">
        <Icon name="image" :size="20" />
        <p>这个人员还没有证件</p>
        <button v-if="!readonly" class="btn btn-sm btn-primary" @click="emit('addCert', person)">
          添加第一个证件
        </button>
      </div>

      <div class="folder">
        <span class="k">目录</span>
        <span class="v mono ellipsis" :title="person.dirName">{{ person.dirName }}</span>
      </div>
      <div class="folder">
        <span class="k">更新</span>
        <span class="v">{{ formatDateTime(person.updated) }}</span>
      </div>
    </div>

    <footer v-if="readonly" class="ro-foot">只读查看 · 需要修改请到电脑上的程序里操作</footer>
    <footer v-else>
      <button class="btn btn-sm" @click="emit('openFolder', person)">
        <Icon name="folder" :size="13" />打开文件夹
      </button>
      <div class="grow" />
      <button class="btn btn-sm btn-danger" @click="emit('remove', person)">
        <Icon name="trash" :size="13" />删除
      </button>
      <button class="btn btn-sm btn-primary" @click="emit('edit', person)">
        <Icon name="pencil" :size="13" />编辑
      </button>
    </footer>
  </aside>
</template>

<style scoped>
.detail {
  /* 窗口拉窄时让右栏先让位，别把中间表格挤成两列 */
  width: clamp(288px, 32vw, var(--detail-w));
  flex: none;
  display: flex;
  flex-direction: column;
  min-height: 0;
  background: var(--panel);
  border-left: 1px solid var(--border);
}

header {
  flex: none;
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: var(--pad) var(--pad) 12px;
  border-bottom: 1px solid var(--border);
}
.avatar {
  flex: none;
  width: 44px;
  height: 44px;
  border-radius: var(--radius-card);
  display: grid;
  place-items: center;
  background: color-mix(in srgb, var(--accent) 22%, transparent);
  color: var(--text);
  font-size: var(--fs);
  font-weight: 600;
}
.who {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding-top: 1px;
}
.line1 {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}
.line1 h2 {
  font-size: var(--fs);
  font-weight: 600;
  min-width: 0;
}
.id {
  font-size: var(--fs-sm);
  color: var(--text-sub);
}

.body {
  flex: 1;
  min-height: 0;
  padding: 12px var(--pad) var(--pad);
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.facts {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 6px;
}
.fact {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 7px 9px;
  border-radius: var(--radius-ctl);
  background: var(--card);
  border: 1px solid var(--border);
}
.fact span {
  font-size: var(--fs-sm);
  color: var(--text-dim);
}
.fact b {
  font-size: var(--fs);
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  /* 右栏被压窄时「1995-05-20」不许断成两行 */
  white-space: nowrap;
}

.notice {
  border-radius: var(--radius-box);
  border: 1px solid var(--border);
  padding: 8px 10px;
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.notice.bad {
  border-color: color-mix(in srgb, var(--danger) 40%, var(--border));
  background: color-mix(in srgb, var(--danger) 8%, transparent);
}
.notice.warn {
  border-color: color-mix(in srgb, var(--warn) 38%, var(--border));
  background: color-mix(in srgb, var(--warn) 8%, transparent);
}
.notice-title {
  display: flex;
  align-items: center;
  gap: 5px;
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--text-sub);
}
.notice.bad .notice-title {
  color: var(--danger);
}
.notice.warn .notice-title {
  color: var(--warn);
}
.notice ul {
  margin: 0;
  padding-left: 16px;
  color: var(--text-sub);
  font-size: var(--fs-sm);
  line-height: 1.7;
}
.chips {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}

.certs-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-top: 2px;
}
.h {
  font-size: var(--fs-sm);
  color: var(--text-sub);
  font-weight: 600;
}
.h i {
  font-style: normal;
  color: var(--text-dim);
  font-weight: 400;
  margin-left: 2px;
}

.grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px;
}

.none {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 22px 12px;
  border: 1px dashed var(--border-hi);
  border-radius: var(--radius-box);
  color: var(--text-dim);
}
.none p {
  font-size: var(--fs-sm);
}

.folder {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: var(--fs-sm);
  min-width: 0;
}
.k {
  flex: none;
  width: 30px;
  color: var(--text-dim);
}
.v {
  color: var(--text-sub);
  min-width: 0;
}

footer {
  flex: none;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 10px var(--pad);
  border-top: 1px solid var(--border);
  background: color-mix(in srgb, var(--panel) 60%, var(--card));
}
.grow {
  flex: 1;
}
.ro-foot {
  justify-content: center;
  font-size: var(--fs-sm);
  color: var(--text-dim);
}
</style>
