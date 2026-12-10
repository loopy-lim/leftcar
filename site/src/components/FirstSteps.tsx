import { SITE_CONTENT } from '../content/site';
import './FirstSteps.css';

export function FirstSteps() {
  const { steps } = SITE_CONTENT;

  return (
    <section
      className="section-container first-steps"
      id="start"
      aria-labelledby="start-title"
      tabIndex={-1}
    >
      <div className="section-heading">
        <h2 id="start-title" className="section-title">
          {steps.title}
        </h2>
        <p className="section-lead">{steps.lead}</p>
      </div>

      <ol className="steps-grid">
        {steps.items.map((step) => (
          <li key={step.number} className="step-item">
            <span className="step-num tabular" aria-hidden="true">
              {step.number}
            </span>
            <div className="step-body">
              <h3>{step.title}</h3>
              <p>{step.description}</p>
            </div>
          </li>
        ))}
      </ol>
    </section>
  );
}
