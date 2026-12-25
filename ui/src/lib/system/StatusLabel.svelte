<script lang="ts">
  import type { StatusText } from './format';

  type Props = { status: StatusText };
  let { status }: Props = $props();
</script>

<span
  class={[
    'label',
    {
      'label-success': status.tone === 'success',
      'label-danger': status.tone === 'danger',
      'label-accent': status.tone === 'accent',
    },
  ]}>{status.text}</span
>
