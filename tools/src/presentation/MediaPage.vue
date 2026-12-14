<script setup lang="ts">
import { OutputFormat } from '../media/domain/media'
import { formatTimestamp } from '../media/domain/time'
import type { MediaGateway } from '../media/application/MediaGateway'
import { createHttpMediaGateway, MEDIA_API_BASE } from '../media/infrastructure/httpMediaGateway'
import ClipRangeEditor from './components/ClipRangeEditor.vue'
import MediaPreview from './components/MediaPreview.vue'
import SiteLayout from './components/SiteLayout.vue'
import { useMediaCutter } from './useMediaCutter'

const props = withDefaults(defineProps<{ gateway?: MediaGateway }>(), {
  gateway: () => createHttpMediaGateway(MEDIA_API_BASE),
})
const cutter = useMediaCutter(props.gateway)
const { url, info, format, range, startText, endText, startError, endError, errorMessage, previewUrl, durationMs, clipLengthMs, rangeMessage, canExport, loading, exporting, previewing } = cutter
const FORMAT_OPTIONS = [
  { value: OutputFormat.Audio, label: 'Audio (mp3)' },
  { value: OutputFormat.Video, label: 'Video (mp4)' },
] as const
</script>

<template>
  <SiteLayout home-href="../">
    <section class="media-page">
      <p class="eyebrow"><span class="status-dot"></span> MEDIA CUTTER</p>
      <h1>Cắt nhạc & tải video</h1>
      <p class="lead">Dán liên kết YouTube (video, shorts) hoặc Facebook (reels, video), chọn đoạn cần lấy, nghe thử rồi tải xuống.</p>

      <form class="panel" @submit.prevent="cutter.load()">
        <label for="media-url">1. Liên kết</label>
        <div class="url-row">
          <input id="media-url" v-model="url" type="url" inputmode="url" autocomplete="off" placeholder="https://www.youtube.com/watch?v=…" :disabled="loading || exporting" />
          <button type="submit" class="btn" :disabled="loading || exporting || url.trim() === ''" aria-label="Tải thông tin video">{{ loading ? 'Đang tải…' : 'Tải thông tin' }}</button>
        </div>
      </form>

      <div class="status" aria-live="polite" role="status">
        <span v-if="loading">Đang lấy thông tin…</span>
        <span v-else-if="exporting">Đang cắt và xử lý, vui lòng chờ…</span>
        <span v-else-if="previewing">Đang tạo bản nghe thử…</span>
      </div>
      <p class="error" role="alert">{{ errorMessage }}</p>

      <template v-if="info !== null">
        <div class="panel info">
          <img v-if="info.thumbnailUrl !== null" :src="info.thumbnailUrl" alt="" referrerpolicy="no-referrer" />
          <div><h2>{{ info.title }}</h2><p>Thời lượng: {{ formatTimestamp(durationMs) }}</p></div>
        </div>

        <fieldset class="panel">
          <legend>2. Định dạng</legend>
          <label v-for="option in FORMAT_OPTIONS" :key="option.value" class="radio"><input v-model="format" type="radio" name="format" :value="option.value" /> {{ option.label }}</label>
        </fieldset>

        <div class="panel">
          <h3>3. Chọn đoạn cắt</h3>
          <ClipRangeEditor
            v-model:start-text="startText" v-model:end-text="endText"
            :range="range" :duration-ms="durationMs" :start-error="startError" :end-error="endError"
            :message="rangeMessage" :clip-length-ms="clipLengthMs"
            @move="cutter.moveTo" @commit="cutter.commitText"
          />
          <MediaPreview :video-id="info.videoId" :range="range" :format="format" :preview-url="previewUrl" :previewing="previewing" :disabled="!canExport" @preview="cutter.preview()" />
        </div>

        <div class="actions">
          <button type="button" class="btn" :disabled="!canExport" aria-label="Cắt và tải xuống" @click="cutter.exportAndDownload()">{{ exporting ? 'Đang xử lý…' : 'Cắt & tải xuống' }}</button>
          <button type="button" class="btn secondary" :disabled="exporting" aria-label="Làm lại, xoá toàn bộ" @click="cutter.reset()">Làm lại</button>
        </div>
      </template>

      <p class="note">Chỉ dùng với nội dung bạn được phép tải. Không có dữ liệu nào được lưu lại sau khi tải xong.</p>
    </section>
  </SiteLayout>
</template>

<style scoped>
.media-page{max-width:760px;padding:56px 0 80px}
.panel{border:1px solid var(--line);border-radius:12px;background:#fbfaf6;padding:20px;margin:0 0 16px}
.panel label,.panel legend,.panel h3{font-size:14px;font-weight:600;margin:0 0 8px;display:block;padding:0}
.url-row{display:flex;gap:10px}
.url-row input{flex:1;min-width:0;padding:11px 12px;border:1px solid var(--line);border-radius:8px;font:15px inherit;background:#fff}
input:focus-visible,.btn:focus-visible{outline:3px solid var(--green);outline-offset:2px}
.btn{padding:11px 20px;border-radius:8px;border:1px solid var(--green);background:var(--green);color:#fff;font:600 14px inherit;cursor:pointer;min-height:44px}
.btn.secondary{background:transparent;color:var(--green)}
.btn:disabled{opacity:.5;cursor:not-allowed}
.status{min-height:24px;font-size:13px;color:var(--muted)}
.error{color:#b3261e;font-size:13px;min-height:20px;margin:0 0 8px}
.info{display:flex;gap:16px;align-items:center}
.info img{width:140px;aspect-ratio:16/9;object-fit:cover;border-radius:8px;background:var(--line)}
.info h2{font-size:16px;margin:0 0 4px;line-height:1.5}
.info p{margin:0;font-size:13px;color:var(--muted)}
fieldset.panel{display:flex;flex-wrap:wrap;gap:20px}
.radio{display:inline-flex!important;align-items:center;gap:8px;font-weight:500!important;cursor:pointer;margin:0!important}
.radio input{width:18px;height:18px;accent-color:var(--green)}
.actions{display:flex;gap:12px;flex-wrap:wrap}
.note{font-size:12px;color:var(--muted);margin-top:24px}
@media (max-width:600px){.url-row{flex-direction:column}.info{flex-direction:column;align-items:flex-start}.info img{width:100%}.actions .btn{flex:1}.media-page{padding-top:32px}}
</style>
