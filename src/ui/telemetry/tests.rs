use super::*;

const FULL_SAMPLE: &str = include_str!("../../../schema/sample-output-full.json");

#[test]
fn jsonl_updates_history_before_producing_a_frame() {
    smol::block_on(async {
        let first = Sample::from_jsonl(FULL_SAMPLE).unwrap();
        let mut second = Sample::from_jsonl(FULL_SAMPLE).unwrap();
        second.metrics.consumption.package_w = 1.25;
        second.vm_stat = None;
        let mut third = Sample::from_jsonl(FULL_SAMPLE).unwrap();
        third.metrics.consumption.package_w = 2.25;

        let mut updates = from_jsonl(
            smol::stream::iter([
                first.to_jsonl(),
                "invalid\n".into(),
                second.to_jsonl(),
                third.to_jsonl(),
            ]),
            2,
        );

        let first = updates.next().await.unwrap().unwrap();
        let session = first.session.unwrap();
        assert!(session.header.machine_desc.contains("Apple M1"));
        assert!(
            session
                .soc_rows
                .rows
                .iter()
                .any(|(label, value)| { label == "GPU cores:" && value == "8" })
        );

        let frame = first.frame;
        assert_eq!(frame.overview.package.spark, [3]);
        assert_eq!(frame.overview.package.spark_max, 48);
        assert!(frame.overview.cpu_summary.starts_with("2.50 W (peak: "));
        assert!(frame.overview.e_meters[0].title.starts_with("E-Cluster: "));
        let cluster_ceiling = frame.overview.e_meters[0].spark_max;
        assert_eq!(
            cluster_ceiling,
            (SPARKLINE_MAX_OVERSHOOT * 100.0_f32) as u64
        );
        assert!(cluster_ceiling > 100);
        assert_eq!(frame.cpu.clusters[0].cpus[0].freq_label, " 50%");
        assert_eq!(frame.gpu.freq_label, " 50%");
        assert!(
            frame
                .memory
                .vm_lines
                .iter()
                .any(|line| { line.spans.iter().any(|span| span.text == "5.50 GB") })
        );

        assert!(matches!(
            updates.next().await,
            Some(Err(crate::error::Error::JsonSample { .. }))
        ));
        let second = updates.next().await.unwrap().unwrap();
        assert!(second.session.is_none());
        assert_eq!(second.frame.overview.package.spark, [3, 1]);
        assert_eq!(
            second.frame.memory.vm_lines[0].spans[0].text,
            "Failed to collect VM statistics"
        );

        let third = updates.next().await.unwrap().unwrap();
        assert_eq!(third.frame.overview.package.spark, [1, 2]);
        assert_eq!(
            third.frame.overview.package.summary,
            "2.25 W (peak: 3.75 W)"
        );
        assert!(updates.next().await.is_none());
    });
}
