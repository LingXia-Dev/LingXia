// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Specimen as StatSpecimen } from '../../charts/src/Stat/Stat.examples';
import { Specimen as SparklineSpecimen } from '../../charts/src/Sparkline/Sparkline.examples';
import { Specimen as BarChartSpecimen } from '../../charts/src/BarChart/BarChart.examples';
import { Specimen as LineChartSpecimen } from '../../charts/src/LineChart/LineChart.examples';
import { Specimen as PieChartSpecimen } from '../../charts/src/PieChart/PieChart.examples';
import { Specimen as ChartSpecimen } from '../../charts/src/Chart/Chart.examples';
import { Specimen as RadarChartSpecimen } from '../../charts/src/RadarChart/RadarChart.examples';
import { Specimen as HeatmapSpecimen } from '../../charts/src/Heatmap/Heatmap.examples';
import { Specimen as ScatterChartSpecimen } from '../../charts/src/ScatterChart/ScatterChart.examples';
import { Specimen as CandlestickChartSpecimen } from '../../charts/src/CandlestickChart/CandlestickChart.examples';
import { Specimen as SankeyChartSpecimen } from '../../charts/src/SankeyChart/SankeyChart.examples';
import { Specimen as FunnelChartSpecimen } from '../../charts/src/FunnelChart/FunnelChart.examples';
import { Specimen as WaterfallChartSpecimen } from '../../charts/src/WaterfallChart/WaterfallChart.examples';
import { Specimen as GaugeChartSpecimen } from '../../charts/src/GaugeChart/GaugeChart.examples';
import { Specimen as BoxplotChartSpecimen } from '../../charts/src/BoxplotChart/BoxplotChart.examples';
import { Specimen as TreemapChartSpecimen } from '../../charts/src/TreemapChart/TreemapChart.examples';
import { Specimen as ChartOverviewSpecimen } from '../../charts/src/ChartOverview/ChartOverview.examples';
import { t } from '@lingxia/view';
import { Category, Tile } from '../components/Layout';
import { doc } from '../components/docText';

export function Content({ onSelect }: { onSelect?: (page: string) => void }) {
  return (
    <>
      <text className="text-body text-muted">{t("category.charts.lead")}</text>
      <Category title={t("count.components", { count: 17 })}>
        <Tile
          name={"Stat"}
          tagline={doc("Stat.tagline", "A number to watch")}
          page={"stat"}
          onSelect={onSelect}
          testId={"open-stat"}
        >
          <StatSpecimen />
        </Tile>
        <Tile
          name={"Sparkline"}
          tagline={doc("Sparkline.tagline", "A trend at a glance")}
          page={"sparkline"}
          onSelect={onSelect}
          testId={"open-sparkline"}
        >
          <SparklineSpecimen />
        </Tile>
        <Tile
          name={"BarChart"}
          tagline={doc("BarChart.tagline", "Compare amounts")}
          page={"bar-chart"}
          onSelect={onSelect}
          testId={"open-bar-chart"}
        >
          <BarChartSpecimen />
        </Tile>
        <Tile
          name={"LineChart"}
          tagline={doc("LineChart.tagline", "A number over time")}
          page={"line-chart"}
          onSelect={onSelect}
          testId={"open-line-chart"}
        >
          <LineChartSpecimen />
        </Tile>
        <Tile
          name={"PieChart"}
          tagline={doc("PieChart.tagline", "Parts of a whole")}
          page={"pie-chart"}
          onSelect={onSelect}
          testId={"open-pie-chart"}
        >
          <PieChartSpecimen />
        </Tile>
        <Tile
          name={"Chart"}
          tagline={doc("Chart.tagline", "A chart's frame")}
          page={"chart"}
          onSelect={onSelect}
          testId={"open-chart"}
        >
          <ChartSpecimen />
        </Tile>
        <Tile
          name={"RadarChart"}
          tagline={doc("RadarChart.tagline", "Measures on a web")}
          page={"radar-chart"}
          onSelect={onSelect}
          testId={"open-radar-chart"}
        >
          <RadarChartSpecimen />
        </Tile>
        <Tile
          name={"Heatmap"}
          tagline={doc("Heatmap.tagline", "Shaded cells")}
          page={"heatmap"}
          onSelect={onSelect}
          testId={"open-heatmap"}
        >
          <HeatmapSpecimen />
        </Tile>
        <Tile
          name={"ScatterChart"}
          tagline={doc("ScatterChart.tagline", "Two measures")}
          page={"scatter-chart"}
          onSelect={onSelect}
          testId={"open-scatter-chart"}
        >
          <ScatterChartSpecimen />
        </Tile>
        <Tile
          name={"CandlestickChart"}
          tagline={doc("CandlestickChart.tagline", "Price candles")}
          page={"candlestick-chart"}
          onSelect={onSelect}
          testId={"open-candlestick-chart"}
        >
          <CandlestickChartSpecimen />
        </Tile>
        <Tile
          name={"SankeyChart"}
          tagline={doc("SankeyChart.tagline", "Flows by stage")}
          page={"sankey-chart"}
          onSelect={onSelect}
          testId={"open-sankey-chart"}
        >
          <SankeyChartSpecimen />
        </Tile>
        <Tile
          name={"FunnelChart"}
          tagline={doc("FunnelChart.tagline", "Stages that narrow")}
          page={"funnel-chart"}
          onSelect={onSelect}
          testId={"open-funnel-chart"}
        >
          <FunnelChartSpecimen />
        </Tile>
        <Tile
          name={"WaterfallChart"}
          tagline={doc("WaterfallChart.tagline", "Changes to a total")}
          page={"waterfall-chart"}
          onSelect={onSelect}
          testId={"open-waterfall-chart"}
        >
          <WaterfallChartSpecimen />
        </Tile>
        <Tile
          name={"GaugeChart"}
          tagline={doc("GaugeChart.tagline", "Progress on a scale")}
          page={"gauge-chart"}
          onSelect={onSelect}
          testId={"open-gauge-chart"}
        >
          <GaugeChartSpecimen />
        </Tile>
        <Tile
          name={"BoxplotChart"}
          tagline={doc("BoxplotChart.tagline", "Spread by group")}
          page={"boxplot-chart"}
          onSelect={onSelect}
          testId={"open-boxplot-chart"}
        >
          <BoxplotChartSpecimen />
        </Tile>
        <Tile
          name={"TreemapChart"}
          tagline={doc("TreemapChart.tagline", "Parts as tiles")}
          page={"treemap-chart"}
          onSelect={onSelect}
          testId={"open-treemap-chart"}
        >
          <TreemapChartSpecimen />
        </Tile>
        <Tile
          name={"ChartOverview"}
          tagline={doc("ChartOverview.tagline", "Zoom and pan")}
          isWide
          page={"chart-overview"}
          onSelect={onSelect}
          testId={"open-chart-overview"}
        >
          <ChartOverviewSpecimen />
        </Tile>
      </Category>
    </>
  );
}
