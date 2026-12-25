<script lang="ts">
  import type { Tone } from '../../system/format';

  type Props = { text: string; tone?: Tone };
  let { text, tone = 'neutral' }: Props = $props();
</script>

<span
  class={[
    'label',
    {
      'label-success': tone === 'success',
      'label-danger': tone === 'danger',
      'label-accent': tone === 'accent',
    },
  ]}>{text}</span
>
